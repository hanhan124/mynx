//! Maps OpenReadout's instrument records and curve tables into the Mynx run.

use super::{instrument, parse_task};
use crate::curve::analyze_melt_curve;
use crate::run_document::{blank_document, well_index};
use mynx_contracts::{
    qpcr_run::{AmplificationPoint, NativeRunFormat, PlateFormat, RunDocument, WellPosition},
    task::MynxError,
};
use openreadout_core::{
    model::{Table, TableInfo},
    reader::Dataset,
};
use openreadout_qpcr::{
    qpcr_report, QpcrDataset, QpcrReportRequest, EDS_FORMAT_ID, RDML_FORMAT_ID,
};
use std::{collections::HashMap, fs::File, io::Read, path::Path};
use zip::ZipArchive;

pub fn parse_standard(path: &str, run_index: u32, format: &str) -> Result<RunDocument, MynxError> {
    let size = std::fs::metadata(path)
        .map_err(|error| MynxError::io(error.to_string()))?
        .len();
    if size > 128 * 1024 * 1024 {
        return Err(MynxError::validation("qPCR 文件超出导入大小限制。"));
    }
    let native_format = detect_native_format(path, format);
    let fallback = |error: openreadout_core::Error| {
        MynxError::validation(format!(
            "{error}。可在仪器软件中导出 RDML、CSV 或 Excel 后重新导入。"
        ))
    };
    let mut dataset = match QpcrDataset::open(Path::new(path)) {
        Ok(dataset) if dataset.format_id() == format => dataset,
        Ok(_) => return Err(MynxError::validation("文件内容与 qPCR 格式不匹配。")),
        Err(error) if format == EDS_FORMAT_ID && run_index == 0 => {
            return instrument::parse_xml_export(path, "Thermo/ABI")
                .or_else(|_| Err(fallback(error)));
        }
        Err(error) => return Err(fallback(error)),
    };
    let info = dataset.info().map_err(fallback)?;
    let results = info
        .tables
        .first()
        .ok_or_else(|| MynxError::validation("文件没有 qPCR 结果表。"))?;
    let runs = results
        .extra
        .get("runs")
        .and_then(|value| value.as_array())
        .ok_or_else(|| MynxError::validation("未找到实验运行。"))?;
    let run = runs
        .get(run_index as usize)
        .ok_or_else(|| MynxError::validation("未找到所选实验运行。"))?;
    let run_name = run
        .get("name")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    let mut request = QpcrReportRequest::default();
    request.run = (!run_name.is_empty()).then(|| run_name.to_string());
    request.max_records = Some(8192);
    let report = qpcr_report(&dataset, &request).map_err(fallback)?;
    if report.truncated || report.records.is_empty() {
        return Err(MynxError::validation(
            "所选运行没有可识别的孔位，或记录数超出支持范围。",
        ));
    }
    // Duplicate run names cannot be distinguished by the upstream report API.
    if runs.len() > 1
        && (run_name.is_empty()
            || runs
                .iter()
                .filter(|r| r["name"].as_str() == Some(run_name))
                .count()
                > 1)
    {
        return Err(MynxError::validation(
            "文件中有重名的运行。请从仪器软件分别导出各次运行。",
        ));
    }
    let dimensions = (run["rows"].as_u64(), run["columns"].as_u64());
    let plate = match dimensions {
        (Some(16), Some(24)) => PlateFormat::Wells384,
        (Some(8), Some(12)) => PlateFormat::Wells96,
        _ => return Err(MynxError::validation("目前支持 8×12 和 16×24 两种板型。")),
    };
    let mut document = blank_document(plate, path.into());
    document.metadata.native_format = native_format;
    document.metadata.instrument = report
        .instrument
        .or_else(|| (format == EDS_FORMAT_ID).then(|| "Thermo/ABI".into()));
    document.metadata.run_date = run["started_at"].as_str().map(str::to_string);
    document.metadata.software_version = results
        .extra
        .get("instrument")
        .and_then(|instrument| instrument["software_version"].as_str())
        .map(str::to_string);
    document.metadata.run_index = run_index;
    document.metadata.run_names = runs
        .iter()
        .map(|r| r["name"].as_str().unwrap_or_default().to_string())
        .collect();
    document.metadata.warnings = info.notes;
    let mut keys = HashMap::new();
    for record in report.records {
        let Some(position) = WellPosition::parse(&record.well) else {
            document
                .metadata
                .warnings
                .push(format!("Skipped invalid well: {}", record.well));
            continue;
        };
        let Some(index) = well_index(plate, position) else {
            return Err(MynxError::validation(format!(
                "{} is outside the plate.",
                position.label()
            )));
        };
        let assignment = document
            .assignments
            .wells
            .get_mut(&position.label())
            .unwrap();
        let well = &mut document.wells[index];
        let target = record.target.unwrap_or_default();
        let dye = record.dye.unwrap_or_default();
        let channel = channel_key(&dye, &target, assignment, well);
        if keys
            .insert((index, target.clone(), dye), channel.clone())
            .is_some()
        {
            return Err(MynxError::validation(format!(
                "{} has duplicate assay records.",
                position.label()
            )));
        }
        if let Some(sample) = record.sample.filter(|sample| !sample.is_empty()) {
            if !assignment.sample_name.is_empty() && assignment.sample_name != sample {
                return Err(MynxError::validation(format!(
                    "{} has conflicting sample names.",
                    position.label()
                )));
            }
            assignment.is_calibrator_sample = report.control_sample.as_ref() == Some(&sample);
            assignment.sample_name = sample;
        }
        if report.reference_targets.contains(&target) {
            assignment.is_reference_gene = true;
            assignment
                .reference_channels
                .get_or_insert_with(Vec::new)
                .push(channel.clone());
        }
        let task = parse_task(record.task.as_deref().unwrap_or_default());
        if well.cq_channels.is_empty() || task == mynx_contracts::qpcr_run::TaskType::Ntc {
            assignment.task_type = task;
        }
        if assignment.target_name.is_empty() {
            assignment.target_name.clone_from(&target);
        }
        assignment.channel_targets.insert(channel.clone(), target);
        let cq = record
            .cq
            .filter(|value| value.is_finite() && !record.cq_undetermined);
        well.cq_channels.insert(channel.clone(), cq);
        let trace = well.traces.entry(channel).or_default();
        trace.reported_tm = record.tm.into_iter().filter(|tm| tm.is_finite()).collect();
        if record.excluded.is_some() {
            assignment.excluded = true;
        }
        trace.vendor_exclusion = record.excluded;
    }
    if keys.is_empty() {
        return Err(MynxError::validation("所选运行没有可识别的孔位。"));
    }
    if format == EDS_FORMAT_ID {
        for (position, group) in eds_biological_groups(path, plate)? {
            if let Some(assignment) = document.assignments.wells.get_mut(&position) {
                assignment.biological_group = group;
            }
        }
    } else if format == RDML_FORMAT_ID {
        let metadata = rdml_sample_metadata(path)?;
        for (sample, (group, calibrator)) in metadata {
            for assignment in document.assignments.wells.values_mut() {
                if assignment.sample_name == sample {
                    assignment.biological_group.clone_from(&group);
                    assignment.is_calibrator_sample = calibrator;
                }
            }
        }
    }

    let mut melting = HashMap::<(usize, String), Vec<(f64, f64)>>::new();
    for info in &info.tables {
        let is_melt = match info.name.as_deref() {
            Some("amplification") => false,
            Some("melt") => true,
            _ => continue,
        };
        let x_column = if is_melt { "temperature" } else { "cycle" };
        for first in (0..info.row_count).step_by(8192) {
            let table = dataset
                .read_table(info.index, first, 8192)
                .map_err(fallback)?;
            if let Some(column) = table.columns.first() {
                for row in 0..column.len() {
                    if !run_name.is_empty() && category(info, &table, "run", row) != run_name {
                        continue;
                    }
                    let Some(index) = WellPosition::parse(category(info, &table, "well", row))
                        .and_then(|position| well_index(plate, position))
                    else {
                        continue;
                    };
                    let target = category(info, &table, "target", row);
                    let dye = category(info, &table, "dye", row);
                    let Some(channel) = keys.get(&(index, target.to_string(), dye.to_string()))
                    else {
                        continue;
                    };
                    let Some(x) = value(info, &table, x_column, row) else {
                        continue;
                    };
                    let Some(rfu) = value(info, &table, "fluorescence", row)
                        .or_else(|| value(info, &table, "corrected", row))
                    else {
                        continue;
                    };
                    if is_melt {
                        melting
                            .entry((index, channel.clone()))
                            .or_default()
                            .push((x, rfu));
                    } else if let Some(trace) = document.wells[index].traces.get_mut(channel) {
                        trace
                            .amplification
                            .push(AmplificationPoint { cycle: x, rfu });
                    }
                }
            }
        }
    }
    for ((index, channel), points) in melting {
        if let Some(trace) = document.wells[index].traces.get_mut(&channel) {
            (trace.melt_curve, trace.melt_peaks) = analyze_melt_curve(&points, 0.0);
        }
    }
    Ok(document)
}

pub fn parse_rdml(path: &str) -> Result<RunDocument, MynxError> {
    parse_standard(path, 0, RDML_FORMAT_ID)
}

pub fn parse_eds(path: &str) -> Result<RunDocument, MynxError> {
    parse_standard(path, 0, EDS_FORMAT_ID)
}

fn detect_native_format(path: &str, format: &str) -> Option<NativeRunFormat> {
    if format == RDML_FORMAT_ID {
        let extension = Path::new(path).extension()?.to_str()?;
        return ["rdml", "rdm"]
            .iter()
            .any(|supported| extension.eq_ignore_ascii_case(supported))
            .then_some(NativeRunFormat::Rdml);
    }
    let extension = Path::new(path).extension()?.to_str()?;
    if format != EDS_FORMAT_ID || !extension.eq_ignore_ascii_case("eds") {
        return None;
    }
    let mut archive = ZipArchive::new(File::open(path).ok()?).ok()?;
    if archive.len() > 4096 {
        return None;
    }
    let mut has_xml_setup = false;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).ok()?;
        match entry.name().to_ascii_lowercase().as_str() {
            "setup/plate_setup.json" => return Some(NativeRunFormat::ThermoEdsJson),
            "apldbio/sds/plate_setup.xml" => has_xml_setup = true,
            _ => {}
        }
    }
    has_xml_setup.then_some(NativeRunFormat::ThermoEdsXml)
}

fn eds_biological_groups(
    path: &str,
    plate: PlateFormat,
) -> Result<HashMap<String, String>, MynxError> {
    let file = File::open(path).map_err(|error| MynxError::io(error.to_string()))?;
    let Ok(mut archive) = ZipArchive::new(file) else {
        return Ok(HashMap::new());
    };
    if archive
        .file_names()
        .any(|name| name.eq_ignore_ascii_case("setup/plate_setup.json"))
    {
        let bytes =
            read_zip_entry_limited(&mut archive, "setup/plate_setup.json", 256 * 1024 * 1024)?;
        let value: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|error| MynxError::validation(format!("无法读取 EDS 板图 JSON：{error}")))?;
        let samples = value
            .get("samples")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|sample| {
                Some((
                    sample.get("name")?.as_str()?.to_string(),
                    sample.get("biogroup")?.as_str()?.to_string(),
                ))
            })
            .collect::<HashMap<_, _>>();
        let mut result = HashMap::new();
        for well in value
            .get("wells")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(index) = well.get("index").and_then(serde_json::Value::as_u64) else {
                continue;
            };
            let Some(sample) = well.get("sampleName").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(group) = samples.get(sample).filter(|group| !group.is_empty()) else {
                continue;
            };
            if let Some(position) = plate_label(plate, index as usize) {
                result.insert(position, group.clone());
            }
        }
        return Ok(result);
    }
    if !archive
        .file_names()
        .any(|name| name.eq_ignore_ascii_case("apldbio/sds/plate_setup.xml"))
    {
        return Ok(HashMap::new());
    }
    let bytes = read_zip_entry_limited(
        &mut archive,
        "apldbio/sds/plate_setup.xml",
        256 * 1024 * 1024,
    )?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| MynxError::validation(format!("EDS 板图 XML 不是 UTF-8：{error}")))?;
    let xml = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 2_000_000,
            ..roxmltree::ParsingOptions::default()
        },
    )
    .map_err(|error| MynxError::validation(format!("无法读取 EDS 板图 XML：{error}")))?;
    let mut groups = HashMap::new();
    for feature_map in xml
        .root_element()
        .children()
        .filter(roxmltree::Node::is_element)
    {
        if feature_map.tag_name().name() != "FeatureMap"
            || feature_map
                .descendants()
                .find(|node| node.has_tag_name("Id"))
                .and_then(|node| node.text())
                != Some("sample")
        {
            continue;
        }
        for feature_value in feature_map.children().filter(roxmltree::Node::is_element) {
            if !feature_value.has_tag_name("FeatureValue") {
                continue;
            }
            let Some(index) = feature_value
                .children()
                .find(|node| node.has_tag_name("Index"))
                .and_then(|node| node.text())
                .and_then(|text| text.parse::<usize>().ok())
            else {
                continue;
            };
            let Some(group) = feature_value
                .descendants()
                .filter(|node| node.has_tag_name("CustomProperty"))
                .find(|property| {
                    property
                        .children()
                        .find(|node| node.has_tag_name("Property"))
                        .and_then(|node| node.text())
                        == Some("MYNX_BIOLOGICAL_GROUP")
                })
                .and_then(|property| {
                    property
                        .children()
                        .find(|node| node.has_tag_name("Value"))
                        .and_then(|node| node.text())
                })
                .filter(|group| !group.is_empty())
            else {
                continue;
            };
            if let Some(position) = plate_label(plate, index) {
                groups.insert(position, group.to_string());
            }
        }
    }
    Ok(groups)
}

fn rdml_sample_metadata(path: &str) -> Result<HashMap<String, (String, bool)>, MynxError> {
    const MAX_XML_BYTES: u64 = 256 * 1024 * 1024;
    let bytes = if let Ok(file) = File::open(path) {
        if let Ok(mut archive) = ZipArchive::new(file) {
            if archive.len() > 4096 {
                return Err(MynxError::validation(
                    "RDML ZIP 容器条目过多，已拒绝读取样本注释。",
                ));
            }
            let mut xml = None;
            for index in 0..archive.len() {
                let entry = archive
                    .by_index(index)
                    .map_err(|error| MynxError::validation(error.to_string()))?;
                if entry.is_dir() || entry.size() > MAX_XML_BYTES || entry.encrypted() {
                    continue;
                }
                let name = entry.name().to_ascii_lowercase();
                if !name.ends_with(".xml") {
                    continue;
                }
                drop(entry);
                let mut entry = archive
                    .by_index(index)
                    .map_err(|error| MynxError::validation(error.to_string()))?;
                let mut bytes = Vec::with_capacity(entry.size() as usize);
                entry
                    .by_ref()
                    .take(MAX_XML_BYTES + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|error| MynxError::io(error.to_string()))?;
                if bytes.len() as u64 > MAX_XML_BYTES {
                    continue;
                }
                if std::str::from_utf8(&bytes)
                    .ok()
                    .and_then(|text| {
                        roxmltree::Document::parse_with_options(
                            text,
                            roxmltree::ParsingOptions {
                                nodes_limit: 2_000_000,
                                ..roxmltree::ParsingOptions::default()
                            },
                        )
                        .ok()
                    })
                    .is_some_and(|document| document.root_element().tag_name().name() == "rdml")
                {
                    xml = Some(bytes);
                    break;
                }
            }
            xml.ok_or_else(|| MynxError::validation("RDML ZIP 中没有可读取的 XML 数据。"))?
        } else {
            std::fs::read(path).map_err(|error| MynxError::io(error.to_string()))?
        }
    } else {
        return Err(MynxError::io("无法打开 RDML 文件。"));
    };
    if bytes.len() as u64 > MAX_XML_BYTES {
        return Err(MynxError::validation("RDML XML 超过 256 MiB 的读取限制。"));
    }
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| MynxError::validation(format!("RDML XML 不是 UTF-8：{error}")))?;
    let xml = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 2_000_000,
            ..roxmltree::ParsingOptions::default()
        },
    )
    .map_err(|error| MynxError::validation(format!("无法读取 RDML 样本注释：{error}")))?;
    let mut samples = HashMap::new();
    for sample in xml
        .root_element()
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "sample")
    {
        let Some(id) = sample.attribute("id") else {
            continue;
        };
        let mut group = String::new();
        let mut calibrator = false;
        for annotation in sample
            .descendants()
            .filter(|node| node.is_element() && node.tag_name().name() == "annotation")
        {
            let property = annotation
                .descendants()
                .find(|node| node.is_element() && node.tag_name().name() == "property")
                .and_then(|node| node.text());
            let value = annotation
                .descendants()
                .find(|node| node.is_element() && node.tag_name().name() == "value")
                .and_then(|node| node.text())
                .unwrap_or_default();
            match property {
                Some("MynxBiologicalGroup") => group = value.to_string(),
                Some("MynxCalibrator") => calibrator = value.eq_ignore_ascii_case("true"),
                _ => {}
            }
        }
        samples.insert(id.to_string(), (group, calibrator));
    }
    Ok(samples)
}

fn read_zip_entry_limited(
    archive: &mut ZipArchive<File>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, MynxError> {
    let mut entry = archive
        .by_name(name)
        .map_err(|error| MynxError::validation(error.to_string()))?;
    if entry.encrypted() || entry.size() > limit {
        return Err(MynxError::validation(format!(
            "ZIP 条目 {name} 已加密或超过读取大小限制。"
        )));
    }
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry
        .by_ref()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| MynxError::io(error.to_string()))?;
    if bytes.len() as u64 > limit {
        return Err(MynxError::validation(format!(
            "ZIP 条目 {name} 超过读取大小限制。"
        )));
    }
    Ok(bytes)
}

fn plate_label(plate: PlateFormat, index: usize) -> Option<String> {
    if index >= plate.well_count() {
        return None;
    }
    let row = index / usize::from(plate.columns());
    let column = index % usize::from(plate.columns());
    Some(format!("{}{:02}", (b'A' + row as u8) as char, column + 1))
}

fn channel_key(
    dye: &str,
    target: &str,
    assignment: &mynx_contracts::qpcr_run::WellAssignment,
    well: &mynx_contracts::qpcr_run::WellData,
) -> String {
    let name = if dye.is_empty() {
        if target.is_empty() {
            "default"
        } else {
            target
        }
    } else {
        dye
    };
    if well.cq_channels.contains_key(name) && assignment.target_for(name) != target {
        format!("{name} · {target}")
    } else {
        name.to_string()
    }
}

fn value(info: &TableInfo, table: &Table, name: &str, row: usize) -> Option<f64> {
    let index = info.columns.iter().position(|column| column.name == name)?;
    table
        .columns
        .get(index)?
        .get(row)
        .copied()
        .filter(|value| value.is_finite())
}

fn category<'a>(info: &'a TableInfo, table: &Table, name: &str, row: usize) -> &'a str {
    let Some(code) = value(info, table, name, row).filter(|code| *code >= 0.0) else {
        return "";
    };
    info.columns
        .iter()
        .find(|column| column.name == name)
        .and_then(|column| column.extra.get("categories"))
        .and_then(|categories| categories.get(code as usize))
        .and_then(|value| value.as_str())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::rdml_sample_metadata;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    #[test]
    fn reads_mynx_sample_annotations_from_rdml() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("annotations.rdml");
        let mut archive = ZipWriter::new(std::fs::File::create(&path).unwrap());
        archive
            .start_file("rdml_data.xml", SimpleFileOptions::default())
            .unwrap();
        archive
            .write_all(br#"<rdml xmlns="http://www.rdml.org"><sample id="Sample 1">
                <annotation><property>MynxBiologicalGroup</property><value>Group A</value></annotation>
                <annotation><property>MynxCalibrator</property><value>true</value></annotation>
            </sample></rdml>"#)
            .unwrap();
        archive.finish().unwrap();

        let metadata = rdml_sample_metadata(path.to_str().unwrap()).unwrap();
        assert_eq!(metadata["Sample 1"], ("Group A".into(), true));
    }
}
