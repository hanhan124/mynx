use super::{finite, parse_task};
use crate::{
    curve::analyze_melt_curve,
    run_document::{blank_document, well_index},
};
use calamine::{Data, Reader};
use csv::ReaderBuilder;
use mynx_contracts::{
    qpcr_run::{
        AmplificationPoint, PlateFormat, RunDocument, RunTableColumns, RunTableMapping,
        RunTablePreview, TaskType, WellPosition,
    },
    task::MynxError,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

const PREVIEW_ROWS: usize = 80;
const MAX_ROWS: usize = 300_000;
const MAX_COLUMNS: usize = 512;
const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;

pub(super) type Rows = Vec<Vec<String>>;

pub(super) struct InputTable {
    pub sheets: Vec<String>,
    pub sheet: String,
    pub rows: Rows,
}

pub fn parse_table(path: &str) -> Result<RunDocument, MynxError> {
    let table = read_table(path, None)?;
    let mapping = suggest_mapping(&table).ok_or_else(|| {
        MynxError::validation("未找到可识别的表头，请在列映射中选择工作表、表头和数据列。")
    })?;
    parse_rows(path, &table.rows, &mapping)
}

pub fn parse_mapped_table(path: &str, mapping: &RunTableMapping) -> Result<RunDocument, MynxError> {
    let table = read_table(path, Some(&mapping.sheet))?;
    parse_rows(path, &table.rows, mapping)
}

pub fn preview_table(path: &str, sheet: Option<&str>) -> Result<RunTablePreview, MynxError> {
    let table = read_table(path, sheet)?;
    let suggested_mapping = suggest_mapping(&table);
    Ok(RunTablePreview {
        sheet_names: table.sheets,
        sheet: table.sheet,
        rows: table
            .rows
            .into_iter()
            .take(PREVIEW_ROWS)
            .map(|row| {
                row.into_iter()
                    .map(|cell| cell.chars().take(160).collect())
                    .collect()
            })
            .collect(),
        suggested_mapping,
    })
}

fn suggest_mapping(table: &InputTable) -> Option<RunTableMapping> {
    table
        .rows
        .iter()
        .take(PREVIEW_ROWS)
        .enumerate()
        .find_map(|(index, row)| {
            let columns = detect_columns(row);
            let cq_or_curve = columns.cq.is_some()
                || (columns.rfu.is_some()
                    && (columns.cycle.is_some() || columns.temperature.is_some()));
            let has_identity =
                columns.well.is_some() || (columns.sample.is_some() && columns.target.is_some());
            (cq_or_curve && has_identity).then(|| RunTableMapping {
                sheet: table.sheet.clone(),
                header_row: index as u32,
                columns,
                plate: None,
            })
        })
}

fn detect_columns(row: &[String]) -> RunTableColumns {
    let labels = row
        .iter()
        .map(|name| {
            name.trim()
                .to_lowercase()
                .replace([' ', '_', '-', '(', ')', '/'], "")
        })
        .collect::<Vec<_>>();
    let find = |names: &[&str]| {
        let mut matches = labels
            .iter()
            .enumerate()
            .filter(|(_, label)| names.contains(&label.as_str()));
        let first = matches.next()?.0 as u32;
        matches.next().is_none().then_some(first)
    };
    RunTableColumns {
        well: find(&["well", "wellposition", "position", "wellid", "孔位"]),
        sample: find(&["sample", "samplename", "sampleid", "样本", "样品"]),
        target: find(&[
            "target",
            "targetname",
            "gene",
            "assay",
            "detector",
            "detectorname",
            "基因",
            "靶标",
        ]),
        cq: find(&[
            "cq",
            "ct",
            "cqvalue",
            "ctvalue",
            "cp",
            "crossingpoint",
            "cq值",
            "ct值",
        ]),
        channel: find(&[
            "channel",
            "dye",
            "fluor",
            "fluorophore",
            "reporter",
            "reporterdye",
            "通道",
        ]),
        role: find(&["task", "tasktype", "roletype", "role", "角色"]),
        cycle: find(&["cycle", "cycles", "循环"]),
        temperature: find(&["temperature", "temp", "tempc", "melttemperature", "温度"]),
        rfu: find(&[
            "rfu",
            "fluorescence",
            "fluorescencevalue",
            "signal",
            "rn",
            "荧光",
        ]),
    }
}

fn parse_rows(
    path: &str,
    rows: &[Vec<String>],
    mapping: &RunTableMapping,
) -> Result<RunDocument, MynxError> {
    let header = mapping.header_row as usize;
    if header >= rows.len() {
        return Err(MynxError::validation("选择的表头不在数据表中。"));
    }
    let columns = &mapping.columns;
    let indices = [
        columns.well,
        columns.sample,
        columns.target,
        columns.cq,
        columns.channel,
        columns.role,
        columns.cycle,
        columns.temperature,
        columns.rfu,
    ];
    let width = rows.iter().map(Vec::len).max().unwrap_or_default();
    let mut used = HashSet::new();
    if indices
        .into_iter()
        .flatten()
        .any(|column| column as usize >= width || !used.insert(column))
    {
        return Err(MynxError::validation(
            "列映射超出表格范围，或同一列被重复指定。",
        ));
    }
    if columns.cq.is_none()
        && (columns.rfu.is_none() || (columns.cycle.is_none() && columns.temperature.is_none()))
    {
        return Err(MynxError::validation(
            "请选择 Cq/Ct 列，或同时选择曲线坐标与荧光列。",
        ));
    }
    let data = rows
        .iter()
        .enumerate()
        .skip(header + 1)
        .filter(|(_, row)| {
            used.iter().any(|column| {
                row.get(*column as usize)
                    .is_some_and(|text| !text.trim().is_empty())
            })
        })
        .collect::<Vec<_>>();
    if data.is_empty() {
        return Err(MynxError::validation("所选表头下没有数据。"));
    }
    let plate = mapping.plate.unwrap_or_else(|| {
        let mut known = HashSet::new();
        let needs_wide_plate = data.iter().any(|(_, row)| {
            let text = field(row, columns.well).trim();
            if text.is_empty() {
                return false;
            }
            known.insert(text.to_owned());
            WellPosition::parse(text)
                .is_some_and(|position| well_index(PlateFormat::Wells96, position).is_none())
                || text.parse::<u16>().is_ok_and(|id| id > 96)
        });
        let unnamed = data
            .iter()
            .filter(|(_, row)| field(row, columns.well).trim().is_empty())
            .count();
        if needs_wide_plate || known.len() + unnamed > 96 {
            PlateFormat::Wells384
        } else {
            PlateFormat::Wells96
        }
    });
    let mut positions = Vec::with_capacity(data.len());
    let mut reserved = HashSet::new();
    for (index, row) in &data {
        let text = field(row, columns.well).trim();
        if text.is_empty() {
            positions.push(None);
        } else {
            let position = checked_position(text, plate).ok_or_else(|| {
                MynxError::validation(format!(
                    "第 {} 行的孔位 {} 不在所选板型中。",
                    index + 1,
                    text
                ))
            })?;
            reserved.insert(position);
            positions.push(Some(position));
        }
    }
    let mut available = (0..plate.rows())
        .flat_map(|row| (0..plate.columns()).map(move |column| WellPosition { row, column }))
        .filter(|position| !reserved.contains(position));
    let mut document = blank_document(plate, path.into());
    let mut melting = HashMap::<(usize, String), Vec<(f64, f64)>>::new();
    let mut unnamed = 0;
    for ((row_index, row), position) in data.into_iter().zip(positions) {
        let position = match position {
            Some(position) => position,
            None => {
                unnamed += 1;
                available.next().ok_or_else(|| {
                    MynxError::validation("未命名的数据行超出孔板容量。请映射实际孔位。")
                })?
            }
        };
        let well_id = well_index(plate, position).unwrap();
        let well = &mut document.wells[well_id];
        let assignment = document
            .assignments
            .wells
            .get_mut(&position.label())
            .unwrap();
        let sample = field(row, columns.sample);
        let target = field(row, columns.target);
        let channel = field(row, columns.channel);
        let channel = if channel.trim().is_empty() {
            "default"
        } else {
            channel
        };
        if !sample.trim().is_empty() {
            assign_name(&mut assignment.sample_name, sample, row_index)?;
        }
        if !target.trim().is_empty() {
            assign_name(
                assignment
                    .channel_targets
                    .entry(channel.into())
                    .or_default(),
                target,
                row_index,
            )?;
            if assignment.target_name.is_empty() {
                assignment.target_name = target.into();
            }
        }
        let role = field(row, columns.role);
        if !role.trim().is_empty() {
            assignment.task_type = parse_task(role);
        } else if assignment.task_type == TaskType::Unknown
            && sample.trim().eq_ignore_ascii_case("NTC")
        {
            assignment.task_type = TaskType::Ntc;
        }
        let cq = field(row, columns.cq);
        let parsed_cq = finite(cq);
        if columns.cq.is_some() && parsed_cq.is_none() && !is_missing_cq(cq) {
            return Err(MynxError::validation(format!(
                "第 {} 行包含无法识别的 Cq/Ct 值。",
                row_index + 1
            )));
        }
        let stored = well.cq_channels.entry(channel.into()).or_insert(None);
        if let Some(value) = parsed_cq {
            if stored.is_some_and(|previous| previous != value) {
                return Err(MynxError::validation(format!(
                    "第 {} 行与同一孔位、通道的 Cq 冲突。",
                    row_index + 1
                )));
            }
            *stored = Some(value);
        }
        if let Some(rfu) = finite(field(row, columns.rfu)) {
            if let Some(cycle) = finite(field(row, columns.cycle)) {
                well.traces
                    .entry(channel.into())
                    .or_default()
                    .amplification
                    .push(AmplificationPoint { cycle, rfu });
            }
            if let Some(temp) = finite(field(row, columns.temperature)) {
                melting
                    .entry((well_id, channel.into()))
                    .or_default()
                    .push((temp, rfu));
            }
        }
    }
    for ((well_id, channel), points) in melting {
        let trace = document.wells[well_id].traces.entry(channel).or_default();
        (trace.melt_curve, trace.melt_peaks) = analyze_melt_curve(&points, 0.0);
    }
    if unnamed > 0 {
        document.metadata.warnings.push(format!(
            "Assigned {unnamed} unnamed rows to free wells in row order."
        ));
    }
    Ok(document)
}

fn assign_name(previous: &mut String, value: &str, index: usize) -> Result<(), MynxError> {
    if !previous.is_empty() && previous != value {
        return Err(MynxError::validation(format!(
            "第 {} 行与同一孔位或通道的样本或靶标标注冲突。",
            index + 1
        )));
    }
    *previous = value.into();
    Ok(())
}

fn checked_position(text: &str, plate: PlateFormat) -> Option<WellPosition> {
    let position = WellPosition::parse(text).or_else(|| {
        let offset = text.parse::<u16>().ok()?.checked_sub(1)?;
        let columns = u16::from(plate.columns());
        WellPosition::new(
            u8::try_from(offset / columns).ok()?,
            (offset % columns) as u8,
        )
    })?;
    well_index(plate, position).map(|_| position)
}

fn field(row: &[String], column: Option<u32>) -> &str {
    column
        .and_then(|index| row.get(index as usize))
        .map(String::as_str)
        .unwrap_or_default()
}

fn is_missing_cq(text: &str) -> bool {
    matches!(
        text.trim().to_ascii_lowercase().as_str(),
        "" | "undetermined" | "n/a" | "na" | "nan" | "-" | "undetected"
    )
}

fn read_table(path: &str, sheet: Option<&str>) -> Result<InputTable, MynxError> {
    read_table_matching(path, sheet, |rows| suggest_mapping(rows).is_some())
}

pub(super) fn read_table_matching(
    path: &str,
    sheet: Option<&str>,
    matches: impl Fn(&InputTable) -> bool,
) -> Result<InputTable, MynxError> {
    let size = fs::metadata(path)
        .map_err(|error| MynxError::io(error.to_string()))?
        .len();
    if size > MAX_FILE_BYTES {
        return Err(MynxError::validation("表格超出导入大小限制。"));
    }
    match Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "xlsx" | "xls" => {
            let mut workbook = calamine::open_workbook_auto(path)
                .map_err(|error| MynxError::io(error.to_string()))?;
            let sheets = workbook.sheet_names().to_vec();
            let mut first = None;
            for name in sheets
                .iter()
                .filter(|name| sheet.is_none_or(|selected| name.as_str() == selected))
            {
                let range = workbook
                    .worksheet_range(name)
                    .map_err(|error| MynxError::io(error.to_string()))?;
                validate_size(range.height(), range.width())?;
                let table = InputTable {
                    sheets: sheets.clone(),
                    sheet: name.clone(),
                    rows: range
                        .rows()
                        .map(|row| row.iter().map(cell_text).collect())
                        .collect(),
                };
                if sheet.is_some() || matches(&table) {
                    return Ok(table);
                }
                first.get_or_insert(table);
            }
            first.ok_or_else(|| MynxError::validation("未找到工作表。"))
        }
        "csv" | "tsv" | "txt" => {
            let bytes = fs::read(path).map_err(|error| MynxError::io(error.to_string()))?;
            let text = decode_text(&bytes)?;
            let delimiter = [b',', b'\t', b';']
                .into_iter()
                .max_by_key(|delimiter| {
                    let mut reader = csv_reader(text.as_bytes(), *delimiter);
                    reader
                        .records()
                        .take(PREVIEW_ROWS)
                        .filter_map(Result::ok)
                        .filter(|row| row.len() > 1)
                        .map(|row| {
                            let columns =
                                detect_columns(&row.iter().map(str::to_string).collect::<Vec<_>>());
                            usize::from(
                                columns.cq.is_some()
                                    && (columns.well.is_some() || columns.sample.is_some()),
                            ) * 10_000
                                + row.len()
                        })
                        .max()
                        .unwrap_or_default()
                })
                .unwrap_or(b',');
            let rows = delimited_rows(&text, delimiter)?;
            Ok(InputTable {
                sheets: vec![String::new()],
                sheet: String::new(),
                rows,
            })
        }
        _ => Err(MynxError::validation(
            "请选择 Excel、CSV、TSV 或 TXT 结果表。",
        )),
    }
}

fn decode_text(bytes: &[u8]) -> Result<String, MynxError> {
    if let Some(data) = bytes
        .strip_prefix(&[0xff, 0xfe])
        .or_else(|| bytes.strip_prefix(&[0xfe, 0xff]))
    {
        let little = bytes[0] == 0xff;
        let words = data
            .chunks_exact(2)
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect::<Vec<_>>();
        return String::from_utf16(&words)
            .map_err(|_| MynxError::validation("UTF-16 表格编码不正确。"));
    }
    std::str::from_utf8(bytes)
        .map(|text| text.trim_start_matches('\u{feff}').to_string())
        .map_err(|_| MynxError::validation("无法识别文本编码。请导出 UTF-8 CSV 或 Excel。"))
}

fn validate_size(rows: usize, width: usize) -> Result<(), MynxError> {
    if rows > MAX_ROWS || width > MAX_COLUMNS {
        return Err(MynxError::validation("表格行数或列数超出导入限制。"));
    }
    Ok(())
}

fn csv_reader(bytes: &[u8], delimiter: u8) -> csv::Reader<&[u8]> {
    ReaderBuilder::new()
        .has_headers(false)
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(bytes)
}

fn delimited_rows(text: &str, delimiter: u8) -> Result<Rows, MynxError> {
    csv_reader(text.as_bytes(), delimiter)
        .records()
        .enumerate()
        .map(|(index, record)| {
            let record =
                record.map_err(|error| MynxError::validation(format!("表格解析失败: {error}")))?;
            validate_size(index + 1, record.len())?;
            Ok(record.iter().map(str::to_string).collect())
        })
        .collect()
}

fn cell_text(value: &Data) -> String {
    if matches!(value, Data::Empty) {
        String::new()
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_row_and_quoted_fields_survive() {
        let rows = delimited_rows(
            "Well,Sample,Target,Cq\nA1,\"Control, baseline\",Ref,20\n",
            b',',
        )
        .unwrap();
        assert_eq!(rows[0], ["Well", "Sample", "Target", "Cq"]);
        assert_eq!(rows[1], ["A1", "Control, baseline", "Ref", "20"]);
    }

    #[test]
    fn manual_mapping_preserves_channels_and_unnamed_wells_in_384_plate() {
        let rows = delimited_rows("qPCR export\nP,S,T,R,D\n, Unnamed ,r,N/A,FAM\nA1,Control,g,21,HEX\nA1,Control,r,NaN,FAM\nP24,Other,r,19,FAM\n", b',').unwrap();
        let mapping = RunTableMapping {
            sheet: String::new(),
            header_row: 1,
            plate: None,
            columns: RunTableColumns {
                well: Some(0),
                sample: Some(1),
                target: Some(2),
                cq: Some(3),
                channel: Some(4),
                ..Default::default()
            },
        };
        let run = parse_rows("test.csv", &rows, &mapping).unwrap();
        assert_eq!(run.plate, PlateFormat::Wells384);
        assert_eq!(run.wells[0].cq_channels["HEX"], Some(21.0));
        assert_eq!(run.wells[0].cq_channels["FAM"], None);
        assert_eq!(run.assignments.wells["A01"].target_for("FAM"), "r");
        assert_eq!(run.assignments.wells["A02"].sample_name, " Unnamed ");
        assert_eq!(run.wells[383].position.label(), "P24");
    }
}
