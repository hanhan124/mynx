use super::{cfx_pcrd, eds_json, eds_xml, rdml};
use mynx_contracts::{
    qpcr_run::{NativeRunFormat, RunDocument},
    task::MynxError,
};
use std::path::Path;

pub(super) fn save_native_run_file(
    document: &RunDocument,
    output: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<(), MynxError> {
    match document.metadata.native_format {
        Some(NativeRunFormat::CfxPcrd) => {
            cfx_pcrd::export_cfx_pcrd_with_cancel(document, output, is_cancelled)
        }
        Some(NativeRunFormat::ThermoEdsXml) => {
            eds_xml::export_thermo_eds_xml(document, output, is_cancelled)
        }
        Some(NativeRunFormat::ThermoEdsJson) => {
            eds_json::export_thermo_eds_json(document, output, is_cancelled)
        }
        Some(NativeRunFormat::Rdml) => rdml::export_rdml(document, output, is_cancelled),
        None => Err(MynxError::validation(
            "此来源格式目前不能原生写回。请导出板图模板或结果表。",
        )),
    }
}
