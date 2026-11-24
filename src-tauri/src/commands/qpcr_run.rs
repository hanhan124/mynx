//! Thin adapters for raw qPCR run import, export and explainable QC.

use mynx_contracts::qpcr::SheetSnapshot;
use mynx_contracts::qpcr_run::{QcConfig, QcReport, RunCalculation, RunDocument};
use mynx_contracts::task::MynxError;

#[tauri::command]
pub async fn qpcr_parse_run_file(path: String) -> Result<RunDocument, MynxError> {
    tauri::async_runtime::spawn_blocking(move || mynx_qpcr::parse_run_file(&path))
        .await
        .map_err(|error| MynxError::internal(error.to_string()))?
}

#[tauri::command]
pub async fn qpcr_export_run_to_table(
    document: RunDocument,
    channel: Option<String>,
) -> Result<SheetSnapshot, MynxError> {
    Ok(mynx_qpcr::export_to_sheet(&document, channel.as_deref()))
}

#[tauri::command]
pub async fn qpcr_calculate_run(
    document: RunDocument,
    channel: String,
    reference_gene: String,
    control_group: String,
) -> Result<RunCalculation, MynxError> {
    tauri::async_runtime::spawn_blocking(move || {
        mynx_qpcr::run_document::calculate_run(&document, &channel, &reference_gene, &control_group)
    })
    .await
    .map_err(|error| MynxError::internal(error.to_string()))?
}

#[tauri::command]
pub async fn qpcr_run_qc_diagnostics(
    document: RunDocument,
    config: Option<QcConfig>,
) -> Result<QcReport, MynxError> {
    tauri::async_runtime::spawn_blocking(move || {
        mynx_qpcr::diagnostics(&document, config.unwrap_or_default())
    })
    .await
    .map_err(|error| MynxError::internal(error.to_string()))
}

#[tauri::command]
pub async fn qpcr_apply_qc_suggestions(
    mut document: RunDocument,
    finding_ids: Vec<String>,
) -> Result<RunDocument, MynxError> {
    document = mynx_qpcr::apply_findings(document, &finding_ids);
    Ok(document)
}
