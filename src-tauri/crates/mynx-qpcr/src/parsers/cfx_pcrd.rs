//! Reader for Bio-Rad CFX `.pcrd` run documents.
//!
//! CFX stores its XML payload in a ZipCrypto archive. The plate reads contain
//! six optical channels, with a model-dependent number of statistics per well;
//! the first statistic is the mean RFU used for the curves shown in Mynx.

use crate::{
    curve::analyze_melt_curve,
    run_document::{blank_document, well_index},
};
use mynx_contracts::{
    qpcr_run::{
        AmplificationPoint, NativeRunFormat, PlateFormat, RunDocument, TaskType, WellPosition,
    },
    task::MynxError,
};
use roxmltree::{Document, Node};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Seek},
};
use zip::ZipArchive;

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_XML_BYTES: u64 = 256 * 1024 * 1024;
const CFX_STANDARD_PASSWORD: &[u8] = b"SecureCompressDecompressKeyiQ5V4Files!!##$$";
const CFX_CHANNEL_COUNT: usize = 6;

#[derive(Debug)]
struct DyeLayer<'a> {
    channel_position: usize,
    name: &'a str,
    wells: Vec<Node<'a, 'a>>,
}

#[derive(Debug)]
struct PlateRead {
    step: u32,
    cycle: f64,
    temperature: Option<f64>,
    channel_means: Vec<Vec<Option<f64>>>,
}

pub(super) fn parse_pcrd(path: &str) -> Result<RunDocument, MynxError> {
    let file = File::open(path).map_err(|error| MynxError::io(error.to_string()))?;
    let length = file
        .metadata()
        .map_err(|error| MynxError::io(error.to_string()))?
        .len();
    if length > MAX_FILE_BYTES {
        return Err(MynxError::validation(
            "CFX PCRD 文件超过 128 MiB 的读取限制。",
        ));
    }

    let bytes = match ZipArchive::new(file) {
        Ok(archive) if archive.len() != 1 => {
            // Keep the legacy XML-bundle importer working for readable PCRD
            // exports that store amplification and melt data separately.
            return super::instrument::parse_xml_export(path, "Bio-Rad CFX");
        }
        Ok(mut archive) => read_archive_entry(&mut archive)?,
        Err(_) => {
            let bytes = std::fs::read(path).map_err(|error| MynxError::io(error.to_string()))?;
            if bytes.len() as u64 > MAX_XML_BYTES {
                return Err(MynxError::validation("CFX PCRD XML 超过安全大小限制。"));
            }
            bytes
        }
    };
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| MynxError::validation("CFX PCRD XML 不是有效的 UTF-8。"))?
        .trim_start_matches('\u{feff}');
    let xml = Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 3_000_000,
            ..roxmltree::ParsingOptions::default()
        },
    )
    .map_err(|error| MynxError::validation(format!("无法解析 CFX PCRD XML：{error}")))?;
    if !tag(xml.root_element(), "experimentalData2") {
        // Older unencrypted exports use their own XML layout rather than the
        // native CFX experimentalData2 schema.
        return super::instrument::parse_xml_export(path, "Bio-Rad CFX");
    }
    parse_document(&xml, path)
}

fn read_archive_entry<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Result<Vec<u8>, MynxError> {
    if archive.len() != 1 {
        return Err(MynxError::validation(
            "CFX PCRD 容器应包含一个实验数据条目；该文件变体暂不支持。",
        ));
    }
    let raw = archive
        .by_index_raw(0)
        .map_err(|error| MynxError::validation(format!("无法读取 CFX PCRD 容器：{error}")))?;
    let size = raw.size();
    let encrypted = raw.encrypted();
    if size > MAX_XML_BYTES {
        return Err(MynxError::validation("CFX PCRD 解压后超过安全大小限制。"));
    }
    drop(raw);

    let mut entry = if encrypted {
        archive.by_index_decrypt(0, CFX_STANDARD_PASSWORD).map_err(|_| {
            MynxError::validation(
                "无法解密此 CFX PCRD。受监管或使用用户密码的文件暂不支持；请使用 CFX 导出的 CSV/RDML 文件。",
            )
        })?
    } else {
        archive
            .by_index(0)
            .map_err(|error| MynxError::validation(format!("无法解压 CFX PCRD：{error}")))?
    };
    let mut bytes = Vec::with_capacity(size as usize);
    entry
        .by_ref()
        .take(MAX_XML_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| MynxError::io(error.to_string()))?;
    if bytes.len() as u64 > MAX_XML_BYTES {
        return Err(MynxError::validation("CFX PCRD 解压后超过安全大小限制。"));
    }
    Ok(bytes)
}

fn parse_document(xml: &Document<'_>, path: &str) -> Result<RunDocument, MynxError> {
    let root = xml.root_element();
    if !tag(root, "experimentalData2") {
        return Err(MynxError::validation(
            "此文件不是受支持的 Bio-Rad CFX PCRD。请导出为 CFX 原生 PCRD 或 CSV/RDML。",
        ));
    }
    let plate_node = first_child(root, "plateSetup2")
        .ok_or_else(|| MynxError::validation("CFX PCRD 缺少 plateSetup2 板图数据。"))?;
    let plate = match (
        attr(plate_node, "rows").and_then(|value| value.parse::<u8>().ok()),
        attr(plate_node, "columns").and_then(|value| value.parse::<u8>().ok()),
    ) {
        (Some(8), Some(12)) => PlateFormat::Wells96,
        (Some(16), Some(24)) => PlateFormat::Wells384,
        _ => {
            return Err(MynxError::validation(
                "Mynx 目前支持 CFX 96 孔和 384 孔文件；此文件使用其他板型。",
            ));
        }
    };
    let layers = parse_dye_layers(plate_node)?;
    if layers.is_empty() {
        return Err(MynxError::validation("CFX PCRD 中没有可识别的荧光通道。"));
    }
    let reads = parse_plate_reads(root, plate)?;
    if reads.is_empty() {
        return Err(MynxError::validation("CFX PCRD 中没有原始荧光读数。"));
    }
    let (amplification_step, melt_step) = select_steps(&reads);
    let mut document = blank_document(plate, path.to_string());
    document.metadata.instrument = Some("Bio-Rad CFX".into());
    document.metadata.native_format = Some(NativeRunFormat::CfxPcrd);
    if let Some(header) = first_child(root, "header") {
        document.metadata.software_version =
            attr(header, "createdByClientAppVersion").map(str::to_string);
        document.metadata.run_date = attr(header, "createdDate").map(str::to_string);
    }

    let references = listed_names(plate_node, "geneNameList", "geneName");
    let calibrators = listed_names(plate_node, "conditionNameList", "conditionName");
    let mut assigned_channels = BTreeSet::new();
    for layer in &layers {
        for sample in &layer.wells {
            let Some(index) =
                attr(*sample, "plateIndex").and_then(|value| value.parse::<usize>().ok())
            else {
                document
                    .metadata
                    .warnings
                    .push("Skipped a CFX plate assignment without a valid plate index.".into());
                continue;
            };
            let Some(position) = position_from_index(plate, index) else {
                document.metadata.warnings.push(format!(
                    "Skipped CFX plate assignment outside the declared {}-well plate (index {index}).",
                    plate.well_count()
                ));
                continue;
            };
            if attr(*sample, "wellSampleType")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("wcEmpty"))
            {
                continue;
            }
            let Some(well_index) = well_index(plate, position) else {
                continue;
            };
            let label = position.label();
            let assignment = document.assignments.wells.get_mut(&label).unwrap();
            let sample_name = attr(*sample, "conditionName")
                .or_else(|| attr(*sample, "condition2Name"))
                .or_else(|| attr(*sample, "sampleId"))
                .unwrap_or_default();
            let biological_group = attr(*sample, "condition2Name").unwrap_or_default();
            let target = attr(*sample, "geneName").unwrap_or_default();
            assign_consistent(&mut assignment.sample_name, sample_name, &label, "sample")?;
            assign_consistent(
                &mut assignment.biological_group,
                biological_group,
                &label,
                "biological group",
            )?;
            if assignment.target_name.is_empty() {
                assignment.target_name = target.to_string();
            }
            if !target.is_empty() {
                assignment
                    .channel_targets
                    .insert(layer.name.to_string(), target.to_string());
            }
            let task = cfx_task_type(attr(*sample, "wellSampleType").unwrap_or_default());
            if assignment.task_type == TaskType::Unknown || task == TaskType::Ntc {
                assignment.task_type = task;
            }
            assignment.is_reference_gene |= references.contains(target);
            let calibrator_name = if biological_group.is_empty() {
                sample_name
            } else {
                biological_group
            };
            assignment.is_calibrator_sample |= calibrators.contains(calibrator_name);
            assignment.reference_channels.get_or_insert_with(Vec::new);
            if references.contains(target) {
                let channels = assignment.reference_channels.as_mut().unwrap();
                if !channels.contains(&layer.name.to_string()) {
                    channels.push(layer.name.to_string());
                }
            }
            document.wells[well_index]
                .cq_channels
                .entry(layer.name.to_string())
                .or_insert(None);
            assigned_channels.insert(layer.channel_position);
        }
    }
    for index in parse_excluded_indices(plate_node) {
        if let Some(position) = position_from_index(plate, index) {
            if let Some(assignment) = document.assignments.wells.get_mut(&position.label()) {
                assignment.excluded = true;
            }
        }
    }

    for (step, is_melt) in [(amplification_step, false), (melt_step, true)] {
        let Some(step) = step else { continue };
        let step_reads = reads
            .iter()
            .filter(|read| read.step == step)
            .collect::<Vec<_>>();
        for layer in &layers {
            if !assigned_channels.contains(&layer.channel_position) {
                continue;
            }
            for well_index in 0..plate.well_count() {
                let active = layer.wells.iter().any(|sample| {
                    attr(*sample, "plateIndex").and_then(|value| value.parse::<usize>().ok())
                        == Some(well_index)
                        && !attr(*sample, "wellSampleType")
                            .is_some_and(|kind| kind.eq_ignore_ascii_case("wcEmpty"))
                });
                if !active {
                    continue;
                }
                let mut points = step_reads
                    .iter()
                    .filter_map(|read| {
                        let value = read
                            .channel_means
                            .get(layer.channel_position)?
                            .get(well_index)?
                            .as_ref()?;
                        if is_melt {
                            Some((read.temperature?, *value))
                        } else {
                            Some((read.cycle, *value))
                        }
                    })
                    .collect::<Vec<_>>();
                points.sort_by(|left, right| left.0.total_cmp(&right.0));
                let well = &mut document.wells[well_index];
                let trace = well.traces.entry(layer.name.to_string()).or_default();
                if is_melt {
                    (trace.melt_curve, trace.melt_peaks) = analyze_melt_curve(&points, 0.0);
                } else {
                    trace.amplification = points
                        .iter()
                        .map(|(cycle, rfu)| AmplificationPoint {
                            cycle: *cycle,
                            rfu: *rfu,
                        })
                        .collect();
                    if well.amplification.is_empty() {
                        well.amplification.clone_from(&trace.amplification);
                    }
                }
                if let Some(sample) = well.traces.get(&layer.name.to_string()) {
                    if is_melt && well.melt_curve.is_empty() {
                        well.melt_curve.clone_from(&sample.melt_curve);
                        well.melt_peaks.clone_from(&sample.melt_peaks);
                    }
                }
            }
        }
    }

    if reads
        .iter()
        .any(|read| read.step != amplification_step.unwrap_or_default())
    {
        if melt_step.is_none() && reads.iter().any(|read| read.temperature.is_some()) {
            document.metadata.warnings.push(
                "CFX file contains multiple read steps; Mynx selected the largest stable-temperature step for amplification.".into(),
            );
        }
    }
    document.metadata.warnings.push(
        "CFX PCRD stores raw fluorescence and analysis settings, but not computed Cq results. Mynx preserves the curves and plate edits; import a CFX Cq export to run ΔΔCt with instrument-reported Cq values.".into(),
    );
    Ok(document)
}

fn parse_dye_layers<'a>(plate: Node<'a, 'a>) -> Result<Vec<DyeLayer<'a>>, MynxError> {
    let Some(list) = first_child(plate, "dyeLayersList") else {
        return Ok(Vec::new());
    };
    let mut layers = Vec::new();
    let mut positions = BTreeSet::new();
    for layer in list.children().filter(|node| tag(*node, "dyeLayer")) {
        let Some(fluor) = first_child(layer, "fluor") else {
            continue;
        };
        let Some(channel_position) = attr(fluor, "channelPosition")
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value < CFX_CHANNEL_COUNT)
        else {
            continue;
        };
        if !positions.insert(channel_position) {
            return Err(MynxError::validation(
                "CFX PCRD 重复定义了荧光通道位置，无法安全映射原始曲线。",
            ));
        }
        let name = attr(fluor, "fluorName")
            .filter(|name| !name.trim().is_empty())
            .unwrap_or("Channel");
        let wells = first_child(layer, "wellSamples")
            .map(|list| {
                list.children()
                    .filter(|node| tag(*node, "wellSample"))
                    .collect()
            })
            .unwrap_or_default();
        layers.push(DyeLayer {
            channel_position,
            name,
            wells,
        });
    }
    layers.sort_by_key(|layer| layer.channel_position);
    Ok(layers)
}

fn parse_plate_reads(root: Node<'_, '_>, plate: PlateFormat) -> Result<Vec<PlateRead>, MynxError> {
    let Some(run_data) = first_child(root, "runData") else {
        return Ok(Vec::new());
    };
    let Some(vector) = first_child(run_data, "plateReadDataVector") else {
        return Ok(Vec::new());
    };
    let mut reads = Vec::new();
    for wrapper in vector.children().filter(|node| tag(*node, "plateRead")) {
        let Some(read) = first_child(wrapper, "PlateRead") else {
            continue;
        };
        let header = read
            .descendants()
            .find(|node| tag(*node, "PlateReadDataHeader"))
            .ok_or_else(|| MynxError::validation("CFX PCRD 的 plateRead 缺少采集头信息。"))?;
        let step = child_text(header, "Step")
            .and_then(|value| value.parse::<u32>().ok())
            .ok_or_else(|| MynxError::validation("CFX PCRD 的采集头缺少有效 Step。"))?;
        let cycle = child_text(header, "Cycle")
            .and_then(finite)
            .ok_or_else(|| MynxError::validation("CFX PCRD 的采集头缺少有效 Cycle。"))?;
        let temperature = child_text(header, "BlockTmp").and_then(finite);
        let channel_count = child_text(header, "ChCount")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(CFX_CHANNEL_COUNT);
        if channel_count == 0 || channel_count > CFX_CHANNEL_COUNT {
            return Err(MynxError::validation("CFX PCRD 的通道数超出支持范围。"));
        }
        let rows = usize::from(plate.rows()) + 1; // CFX includes one optical reference row.
        let columns = usize::from(plate.columns());
        let stride_wells = rows * columns;
        let values_node = read
            .descendants()
            .find(|node| tag(*node, "Data"))
            .and_then(|data| first_child(data, "PAr"))
            .and_then(|values| values.text())
            .ok_or_else(|| MynxError::validation("CFX PCRD 的 plateRead 缺少荧光数组。"))?;
        let values = values_node
            .split(';')
            .map(|value| finite(value.trim()))
            .collect::<Vec<_>>();
        let denominator = channel_count * stride_wells;
        if values.len() % denominator != 0 {
            return Err(MynxError::validation(
                "CFX PCRD 的荧光数组维度与板型不匹配；该仪器软件版本暂不支持。",
            ));
        }
        let stats = values.len() / denominator;
        if !matches!(stats, 2 | 4) {
            return Err(MynxError::validation(format!(
                "CFX PCRD 每孔统计字段数量为 {stats}，当前无法安全解码。"
            )));
        }
        let mut channel_means = vec![vec![None; plate.well_count()]; channel_count];
        for (channel, wells) in channel_means.iter_mut().enumerate() {
            let channel_offset = channel * stride_wells * stats;
            for (well_index, mean) in wells.iter_mut().enumerate() {
                *mean = values
                    .get(channel_offset + well_index * stats)
                    .copied()
                    .flatten();
            }
        }
        reads.push(PlateRead {
            step,
            cycle,
            temperature,
            channel_means,
        });
    }
    Ok(reads)
}

fn select_steps(reads: &[PlateRead]) -> (Option<u32>, Option<u32>) {
    let mut by_step = BTreeMap::<u32, Vec<&PlateRead>>::new();
    for read in reads {
        by_step.entry(read.step).or_default().push(read);
    }
    let melt_step = by_step
        .iter()
        .filter_map(|(step, reads)| {
            let temperatures = reads
                .iter()
                .filter_map(|read| read.temperature)
                .collect::<Vec<_>>();
            if temperatures.len() < 3 {
                return None;
            }
            let min = temperatures.iter().copied().fold(f64::INFINITY, f64::min);
            let max = temperatures
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            (max - min > 1.0).then_some((*step, max - min, reads.len()))
        })
        .max_by(|left, right| {
            left.1
                .total_cmp(&right.1)
                .then_with(|| left.2.cmp(&right.2))
        })
        .map(|(step, _, _)| step);
    let amplification_step = by_step
        .iter()
        .filter(|(step, _)| Some(**step) != melt_step)
        .max_by(|left, right| {
            left.1
                .len()
                .cmp(&right.1.len())
                .then_with(|| right.0.cmp(left.0))
        })
        .map(|(step, _)| *step);
    (amplification_step, melt_step)
}

fn listed_names(plate: Node<'_, '_>, list_name: &str, item_name: &str) -> BTreeSet<String> {
    first_child(plate, list_name)
        .into_iter()
        .flat_map(|list| list.children())
        .filter(|item| tag(*item, item_name))
        .filter(|item| attr(*item, "isControlReference").is_some_and(is_true))
        .filter_map(|item| attr(item, "shortName").map(str::to_string))
        .collect()
}

fn parse_excluded_indices(plate: Node<'_, '_>) -> BTreeSet<usize> {
    first_child(plate, "excludedWellsList")
        .and_then(|list| attr(list, "excludedWellsIndexes"))
        .unwrap_or_default()
        .split(',')
        .filter_map(|value| value.trim().parse::<usize>().ok())
        .collect()
}

fn position_from_index(plate: PlateFormat, index: usize) -> Option<WellPosition> {
    if index >= plate.well_count() {
        return None;
    }
    WellPosition::new(
        (index / usize::from(plate.columns())) as u8,
        (index % usize::from(plate.columns())) as u8,
    )
}

fn assign_consistent(
    current: &mut String,
    incoming: &str,
    well: &str,
    field: &str,
) -> Result<(), MynxError> {
    if incoming.is_empty() {
        return Ok(());
    }
    if !current.is_empty() && current != incoming {
        return Err(MynxError::validation(format!(
            "CFX {well} 在不同通道中有冲突的{field}名称，无法映射到单个孔位。"
        )));
    }
    *current = incoming.to_string();
    Ok(())
}

fn cfx_task_type(value: &str) -> TaskType {
    match value.to_ascii_lowercase().as_str() {
        "wcstandard" => TaskType::Standard,
        "wcntc" => TaskType::Ntc,
        "wcpostivecontrol" | "wcpositivecontrol" => TaskType::Positive,
        _ => TaskType::Unknown,
    }
}

fn first_child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|child| tag(*child, name))
}

fn child_text<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<&'a str> {
    first_child(node, name)?.text()
}

fn attr<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<&'a str> {
    node.attribute(name)
}

fn tag(node: Node<'_, '_>, expected: &str) -> bool {
    node.is_element() && node.tag_name().name().eq_ignore_ascii_case(expected)
}

fn finite(value: &str) -> Option<f64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

fn is_true(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn archive_with_xml(xml: &str) -> tempfile::TempPath {
        let path = tempfile::NamedTempFile::new().unwrap().into_temp_path();
        let file = File::create(&path).unwrap();
        let mut archive = ZipWriter::new(file);
        archive
            .start_file("test.pcrd", SimpleFileOptions::default())
            .unwrap();
        archive.write_all(xml.as_bytes()).unwrap();
        archive.finish().unwrap();
        path
    }

    fn plate_read(step: u32, cycle: u32, temperature: f64, a1: f64) -> String {
        let mut values = vec![0.0; 9 * 12 * 6 * 4];
        values[0] = a1;
        format!(
            "<plateRead><PlateRead><Hdr><PlateReadDataHeader><Step>{step}</Step><Cycle>{cycle}</Cycle><BlockTmp>{temperature}</BlockTmp><NumRows>9</NumRows><NumCols>12</NumCols><ChCount>6</ChCount></PlateReadDataHeader></Hdr><Data><PAr>{}</PAr></Data></PlateRead></plateRead>",
            values.iter().map(f64::to_string).collect::<Vec<_>>().join(";")
        )
    }

    #[test]
    fn reads_cfx96_assignments_curves_and_vendor_exclusions() {
        let reads = [
            plate_read(2, 1, 60.0, 100.0),
            plate_read(2, 2, 60.0, 250.0),
            plate_read(6, 1, 80.0, 50.0),
            plate_read(6, 2, 85.0, 20.0),
            plate_read(6, 3, 90.0, 0.0),
        ]
        .join("");
        let xml = format!(
            "<experimentalData2><header createdDate=\"2026-01-01\" createdByClientAppVersion=\"4.1\"/><plateSetup2 rows=\"8\" columns=\"12\"><geneNameList><geneName shortName=\"Ref\" isControlReference=\"true\"/></geneNameList><conditionNameList><conditionName shortName=\"Control\" isControlReference=\"false\"/><conditionName shortName=\"0Hr\" isControlReference=\"true\"/></conditionNameList><dyeLayersList><dyeLayer><fluor channelPosition=\"0\" fluorName=\"FAM\"/><wellSamples><wellSample plateIndex=\"0\" wellSampleType=\"wcSample\" geneName=\"Ref\" conditionName=\"Control\" condition2Name=\"0Hr\"/><wellSample plateIndex=\"1\" wellSampleType=\"wcNTC\" geneName=\"Ref\" conditionName=\"NTC\"/><wellSample plateIndex=\"2\" wellSampleType=\"wcEmpty\"/></wellSamples></dyeLayer></dyeLayersList><excludedWellsList excludedWellsIndexes=\"1\"/></plateSetup2><runData><plateReadDataVector>{reads}</plateReadDataVector></runData></experimentalData2>"
        );
        let path = archive_with_xml(&xml);
        let run = parse_pcrd(path.to_str().unwrap()).unwrap();

        assert_eq!(run.plate, PlateFormat::Wells96);
        assert_eq!(run.metadata.software_version.as_deref(), Some("4.1"));
        assert_eq!(run.assignments.wells["A01"].sample_name, "Control");
        assert_eq!(run.assignments.wells["A01"].biological_group, "0Hr");
        assert!(run.assignments.wells["A01"].is_reference_gene);
        assert!(run.assignments.wells["A01"].is_calibrator_sample);
        assert_eq!(run.wells[0].cq_channels["FAM"], None);
        assert_eq!(run.wells[0].traces["FAM"].amplification.len(), 2);
        assert_eq!(run.wells[0].traces["FAM"].melt_curve.len(), 3);
        assert_eq!(run.assignments.wells["A02"].task_type, TaskType::Ntc);
        assert!(run.assignments.wells["A02"].excluded);
        assert!(run.wells[2].cq_channels.is_empty());
    }

    #[test]
    fn reads_cfx384_two_statistic_payload_layout() {
        let mut values = vec![0.0; 17 * 24 * 6 * 2];
        let well_index = 383;
        values[well_index * 2] = 7.0;
        values[well_index * 2 + 1] = 0.5;
        let payload = values
            .iter()
            .map(f64::to_string)
            .collect::<Vec<_>>()
            .join(";");
        let read = format!(
            "<plateRead><PlateRead><Hdr><PlateReadDataHeader><Step>2</Step><Cycle>1</Cycle><BlockTmp>60</BlockTmp><NumRows>17</NumRows><NumCols>24</NumCols><ChCount>6</ChCount></PlateReadDataHeader></Hdr><Data><PAr>{payload}</PAr></Data></PlateRead></plateRead>"
        );
        let xml = format!(
            "<experimentalData2><plateSetup2 rows=\"16\" columns=\"24\"><dyeLayersList><dyeLayer><fluor channelPosition=\"0\" fluorName=\"FAM\"/><wellSamples><wellSample plateIndex=\"383\" wellSampleType=\"wcSample\" geneName=\"T\" conditionName=\"S\"/></wellSamples></dyeLayer></dyeLayersList></plateSetup2><runData><plateReadDataVector>{read}</plateReadDataVector></runData></experimentalData2>"
        );
        let path = archive_with_xml(&xml);
        let run = parse_pcrd(path.to_str().unwrap()).unwrap();

        assert_eq!(run.plate, PlateFormat::Wells384);
        assert_eq!(run.wells[383].position.label(), "P24");
        assert_eq!(run.wells[383].traces["FAM"].amplification[0].rfu, 7.0);
    }
}
