//! Instrument and table importers. Every importer produces the same
//! RunDocument, with warnings retained in metadata for traceability.

mod instrument;
mod table;

pub use instrument::{parse_eds, parse_pcrd, parse_rdml};
pub use table::parse_table;

use mynx_contracts::qpcr_run::RunDocument;
use mynx_contracts::task::MynxError;

pub fn parse_run_file(path: &str) -> Result<RunDocument, MynxError> {
    let ext = std::path::Path::new(path).extension().and_then(|value| value.to_str()).unwrap_or_default().to_ascii_lowercase();
    match ext.as_str() {
        "pcrd" => parse_pcrd(path),
        "eds" => parse_eds(path),
        "rdml" => parse_rdml(path),
        "xlsx" | "xls" | "csv" | "tsv" | "txt" => parse_table(path),
        _ => Err(MynxError::validation("不支持的 qPCR 文件格式。请导出为 .pcrd、.eds、.rdml、.xlsx、.xls、.csv 或 .txt。")),
    }
}
