//! Vendor-file exporters for edited qPCR runs.

mod archive;
pub mod cfx_pcrd;
mod eds_json;
mod eds_xml;
mod native;
mod rdml;

use mynx_contracts::{qpcr_run::RunDocument, task::MynxError};
use std::path::Path;

pub fn save_native_run_file(
    document: &RunDocument,
    output: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<(), MynxError> {
    native::save_native_run_file(document, output, is_cancelled)
}
