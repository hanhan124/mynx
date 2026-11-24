use crate::curve::analyze_melt_curve;
use crate::run_document::{blank_document, replace_well};
use calamine::{Data, Reader};
use csv::ReaderBuilder;
use mynx_contracts::qpcr_run::{PlateFormat, TaskType, WellPosition};
use mynx_contracts::qpcr_run::RunDocument;
use mynx_contracts::task::MynxError;
use std::fs;

pub fn parse_table(path: &str) -> Result<RunDocument, MynxError> {
    let rows = read_rows(path)?;
    let header_index = rows.iter().take(30).position(|row| {
        let names = row.iter().map(|value| normalize(value)).collect::<Vec<_>>();
        find_column(&names, &["sample", "samplename", "sampleid"]).is_some() && (find_column(&names, &["cq", "ct", "cqvalue", "ctvalue"]).is_some() || find_column(&names, &["well", "wellposition", "position"]).is_some())
    }).ok_or_else(|| MynxError::validation("未找到可识别的表头。请在导入时手动映射 Sample、Target、Cq/Ct 与 Well 列。"))?;
    let headers = rows[header_index].iter().map(|value| normalize(value)).collect::<Vec<_>>();
    let sample_col = find_column(&headers, &["sample", "samplename", "sampleid"]);
    let target_col = find_column(&headers, &["target", "targetname", "gene", "assay"]);
    let cq_col = find_column(&headers, &["cq", "ct", "cqvalue", "ctvalue"]);
    let well_col = find_column(&headers, &["well", "wellposition", "position"]);
    let channel_col = find_column(&headers, &["channel", "dye", "fluor", "fluorophore"]);
    let cycle_col = find_column(&headers, &["cycle", "cycles"]);
    let rfu_col = find_column(&headers, &["rfu", "fluorescence", "fluorescencevalue", "signal"]);
    let temp_col = find_column(&headers, &["temperature", "temp", "tempc", "melttemperature"]);
    let task_col = find_column(&headers, &["task", "roletype", "role"]);
    let detected_384 = well_col.map(|column| rows.iter().skip(header_index + 1).any(|row| row.get(column).and_then(|value| WellPosition::parse(value)).is_some_and(|position| position.row >= 8 || position.column >= 12))).unwrap_or(false);
    let mut document = blank_document(if detected_384 { PlateFormat::Wells384 } else { PlateFormat::Wells96 }, path.to_string());
    let mut next_position = 0usize;
    for row in rows.iter().skip(header_index + 1) {
        let position = well_col.and_then(|column| row.get(column)).and_then(|value| WellPosition::parse(value)).or_else(|| { let position = WellPosition { row: (next_position / 12) as u8, column: (next_position % 12) as u8 }; next_position += 1; Some(position) });
        let Some(position) = position else { continue; };
        let mut well = document.wells.iter().find(|item| item.position == position).cloned().unwrap_or_else(|| crate::run_document::empty_well(position));
        if let Some(column) = cq_col {
            let channel = channel_col.and_then(|index| row.get(index)).filter(|value| !value.trim().is_empty()).cloned().unwrap_or_else(|| "default".into());
            let value = row.get(column).and_then(|value| parse_cq(value));
            well.cq_channels.insert(channel, value);
        }
        if let (Some(cycle), Some(rfu)) = (cycle_col.and_then(|column| row.get(column)).and_then(|value| value.parse::<f64>().ok()), rfu_col.and_then(|column| row.get(column)).and_then(|value| value.parse::<f64>().ok())) { well.amplification.push(mynx_contracts::qpcr_run::AmplificationPoint { cycle, rfu }); }
        if let (Some(temp), Some(rfu)) = (temp_col.and_then(|column| row.get(column)).and_then(|value| value.parse::<f64>().ok()), rfu_col.and_then(|column| row.get(column)).and_then(|value| value.parse::<f64>().ok())) { let raw = well.melt_curve.iter().map(|point| (point.temp_c, point.rfu)).chain(std::iter::once((temp, rfu))).collect::<Vec<_>>(); let (curve, peaks) = analyze_melt_curve(&raw, 0.0); well.melt_curve = curve; well.melt_peaks = peaks; }
        replace_well(&mut document, well);
        if let Some(assignment) = document.assignments.wells.get_mut(&position.label()) {
            if let Some(column) = sample_col { assignment.sample_name = row.get(column).cloned().unwrap_or_default(); }
            if let Some(column) = target_col { assignment.target_name = row.get(column).cloned().unwrap_or_default(); }
            if let Some(column) = task_col { assignment.task_type = parse_task(row.get(column).map(String::as_str).unwrap_or_default()); }
        }
    }
    Ok(document)
}

fn read_rows(path: &str) -> Result<Vec<Vec<String>>, MynxError> {
    let extension = std::path::Path::new(path).extension().and_then(|value| value.to_str()).unwrap_or_default().to_ascii_lowercase();
    if extension == "xlsx" || extension == "xls" {
        let mut workbook = calamine::open_workbook_auto(path).map_err(|error| MynxError::io(format!("无法读取 Excel 文件: {}", error)))?;
        let sheet = workbook.sheet_names().first().cloned().ok_or_else(|| MynxError::validation("Excel 文件没有工作表"))?;
        let range = workbook.worksheet_range(&sheet).map_err(|error| MynxError::io(error.to_string()))?;
        return Ok(range.rows().map(|row| row.iter().map(cell_text).collect()).collect());
    }
    let bytes = fs::read(path).map_err(|error| MynxError::io(error.to_string()))?;
    let text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
    let delimiter = if text.chars().take(4096).filter(|character| *character == '\t').count() > text.chars().take(4096).filter(|character| *character == ',').count() { b'\t' } else { b',' };
    delimited_rows(&text, delimiter)
}

fn delimited_rows(text: &str, delimiter: u8) -> Result<Vec<Vec<String>>, MynxError> {
    let mut reader = ReaderBuilder::new()
        .has_headers(false)
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(text.as_bytes());
    reader.records().map(|record| record.map(|record| record.iter().map(str::to_string).collect()).map_err(|error| MynxError::validation(format!("表格解析失败: {}", error)))).collect()
}

fn cell_text(value: &Data) -> String { match value { Data::Empty => String::new(), Data::String(value) => value.clone(), Data::Int(value) => value.to_string(), Data::Float(value) => value.to_string(), Data::Bool(value) => value.to_string(), Data::DateTimeIso(value) | Data::DurationIso(value) => value.clone(), Data::DateTime(value) => value.to_string(), Data::Error(value) => value.to_string() } }
fn normalize(value: &str) -> String { value.trim().to_ascii_lowercase().replace([' ', '_', '-', '(', ')', '/', '\\'], "") }
fn find_column(headers: &[String], aliases: &[&str]) -> Option<usize> { headers.iter().position(|header| aliases.iter().any(|alias| header == alias)) }
fn parse_cq(value: &str) -> Option<f64> { let normalized = value.trim().to_ascii_lowercase(); if normalized.is_empty() || matches!(normalized.as_str(), "undetermined" | "n/a" | "na" | "nan" | "-") { None } else { normalized.parse::<f64>().ok().filter(|value| value.is_finite()) } }
fn parse_task(value: &str) -> TaskType { match normalize(value).as_str() { "standard" | "std" => TaskType::Standard, "ntc" | "notemplatecontrol" => TaskType::Ntc, "positive" | "positivecontrol" => TaskType::Positive, _ => TaskType::Unknown } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_common_missing_cq_tokens() {
        for value in ["", "Undetermined", "N/A", "NaN", "-"] { assert_eq!(parse_cq(value), None); }
        assert_eq!(parse_cq(" 23.5 "), Some(23.5));
    }

    #[test]
    fn maps_task_aliases() {
        assert_eq!(parse_task("NTC"), TaskType::Ntc);
        assert_eq!(parse_task("positive control"), TaskType::Positive);
        assert_eq!(parse_task("unknown"), TaskType::Unknown);
    }

    #[test]
    fn csv_keeps_first_header_and_quoted_fields() {
        let rows = delimited_rows("Well,Sample,Target,Cq\nA1,\"Control, baseline\",Ref,20\n", b',')
            .expect("CSV parses");
        assert_eq!(rows[0], ["Well", "Sample", "Target", "Cq"]);
        assert_eq!(rows[1], ["A1", "Control, baseline", "Ref", "20"]);
    }
}
