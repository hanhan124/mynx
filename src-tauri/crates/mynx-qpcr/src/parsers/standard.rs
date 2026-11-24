//! Maps OpenReadout's instrument records and curve tables into the Mynx run.

use super::{instrument, parse_task};
use crate::curve::analyze_melt_curve;
use crate::run_document::{blank_document, well_index};
use mynx_contracts::{
    qpcr_run::{AmplificationPoint, PlateFormat, RunDocument, WellPosition},
    task::MynxError,
};
use openreadout_core::{
    model::{Table, TableInfo},
    reader::Dataset,
};
use openreadout_qpcr::{
    qpcr_report, QpcrDataset, QpcrReportRequest, EDS_FORMAT_ID, RDML_FORMAT_ID,
};
use std::{collections::HashMap, path::Path};

pub fn parse_standard(path: &str, run_index: u32, format: &str) -> Result<RunDocument, MynxError> {
    let size = std::fs::metadata(path)
        .map_err(|error| MynxError::io(error.to_string()))?
        .len();
    if size > 128 * 1024 * 1024 {
        return Err(MynxError::validation("qPCR 文件超出导入大小限制。"));
    }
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
        trace.vendor_exclusion = record.excluded;
    }
    if keys.is_empty() {
        return Err(MynxError::validation("所选运行没有可识别的孔位。"));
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
