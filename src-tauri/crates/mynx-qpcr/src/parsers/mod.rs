//! Instrument and table importers. Every importer produces the same
//! RunDocument, with warnings retained in metadata for traceability.

mod instrument;
mod cfx_pcrd;
mod standard;
mod table;

pub use instrument::parse_pcrd;
pub use standard::{parse_eds, parse_rdml};
pub use table::{parse_mapped_table, parse_table, preview_table};

use mynx_contracts::qpcr_run::RunDocument;
use mynx_contracts::task::MynxError;

pub fn parse_run_file(path: &str) -> Result<RunDocument, MynxError> {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "pcrd" => parse_pcrd(path),
        "eds" => parse_eds(path),
        "rdml" | "rdm" => parse_rdml(path),
        "xlsx" | "xls" | "csv" | "tsv" | "txt" => parse_table(path),
        _ => Err(MynxError::validation(
            "不支持的 qPCR 文件格式。请导出为 .pcrd、.eds、.rdml、.xlsx、.xls、.csv 或 .txt。",
        )),
    }
}

pub fn parse_run_plate(path: &str, run_index: u32) -> Result<RunDocument, MynxError> {
    if run_index == 0 {
        return parse_run_file(path);
    }
    let extension = std::path::Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let format = match extension.to_ascii_lowercase().as_str() {
        "rdml" | "rdm" => openreadout_qpcr::RDML_FORMAT_ID,
        "eds" => openreadout_qpcr::EDS_FORMAT_ID,
        _ => return Err(MynxError::validation("此文件不包含多个运行。")),
    };
    standard::parse_standard(path, run_index, format)
}

fn finite(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

fn parse_task(value: &str) -> mynx_contracts::qpcr_run::TaskType {
    use mynx_contracts::qpcr_run::TaskType;
    let key = value.to_ascii_lowercase().replace([' ', '_', '-'], "");
    match key.as_str() {
        "standard" | "std" | "标准" => TaskType::Standard,
        "ntc" | "notemplatecontrol" | "无模板对照" => TaskType::Ntc,
        "positive" | "positivecontrol" | "pos" | "阳性对照" => TaskType::Positive,
        _ => TaskType::Unknown,
    }
}
