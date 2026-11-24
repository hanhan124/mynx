//! Thin adapters for raw qPCR run import, export and explainable QC.

use mynx_contracts::qpcr::SheetSnapshot;
use mynx_contracts::qpcr_run::{
    PlateFormat, QpcrExperimentDocument, QcConfig, QcReport, RunCalculation, RunDocument,
    RunTableMapping, RunTablePreview,
};
use mynx_contracts::task::{ErrorCode, MynxError, TaskKind};
use std::path::Path;
use tauri::{ipc::Channel, AppHandle, State};
use tauri_plugin_fs::FsExt;

use crate::state::SharedState;

#[tauri::command]
pub async fn qpcr_parse_run_file(
    app: AppHandle,
    state: State<'_, SharedState>,
    path: String,
    run_index: Option<u32>,
    on_started: Channel<u64>,
) -> Result<RunDocument, MynxError> {
    check_path(&app, &path)?;
    import_job(&state, on_started, move || {
        mynx_qpcr::parsers::parse_run_plate(&path, run_index.unwrap_or(0))
    })
    .await
}

#[tauri::command]
pub async fn qpcr_save_native_run_file(
    app: AppHandle,
    state: State<'_, SharedState>,
    document: RunDocument,
    path: String,
    on_started: Channel<u64>,
) -> Result<(), MynxError> {
    if !app.fs_scope().is_allowed(&path) {
        return Err(MynxError::validation("请选择要保存的原生 qPCR 文件路径。"));
    }
    let job = state.jobs.start(TaskKind::QpcrExcel, "qPCR native save");
    let _ = on_started.send(job.id);
    let token = job.token.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        mynx_qpcr::export::save_native_run_file(&document, Path::new(&path), || {
            token.is_cancelled()
        })
    })
    .await
    .map_err(|error| MynxError::internal(error.to_string()))
    .and_then(|result| result);
    match &result {
        Ok(()) => job.succeed(),
        Err(error) if error.code == ErrorCode::Cancelled => job.mark_cancelled(),
        Err(error) => job.fail(error.message.clone()),
    }
    result
}

#[tauri::command]
pub async fn qpcr_preview_run_table(
    app: AppHandle,
    state: State<'_, SharedState>,
    path: String,
    sheet: Option<String>,
    on_started: Channel<u64>,
) -> Result<RunTablePreview, MynxError> {
    check_path(&app, &path)?;
    import_job(&state, on_started, move || {
        mynx_qpcr::parsers::preview_table(&path, sheet.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn qpcr_import_mapped_table(
    app: AppHandle,
    state: State<'_, SharedState>,
    path: String,
    mapping: RunTableMapping,
    on_started: Channel<u64>,
) -> Result<RunDocument, MynxError> {
    check_path(&app, &path)?;
    import_job(&state, on_started, move || {
        mynx_qpcr::parsers::parse_mapped_table(&path, &mapping)
    })
    .await
}

fn check_path(app: &AppHandle, path: &str) -> Result<(), MynxError> {
    if !app.fs_scope().is_allowed(path) {
        return Err(MynxError::validation("请选择要导入的 qPCR 文件。"));
    }
    Ok(())
}

async fn import_job<T: Send + 'static>(
    state: &SharedState,
    on_started: Channel<u64>,
    operation: impl FnOnce() -> Result<T, MynxError> + Send + 'static,
) -> Result<T, MynxError> {
    let job = state.jobs.start(TaskKind::QpcrExcel, "qPCR import");
    let _ = on_started.send(job.id);
    let token = job.token.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        if token.is_cancelled() {
            return Err(MynxError::cancelled());
        }
        operation()
    })
    .await
    .map_err(|error| MynxError::internal(error.to_string()))
    .and_then(|result| result);
    if job.token.is_cancelled() {
        job.mark_cancelled();
        return Err(MynxError::cancelled());
    }
    match &result {
        Ok(_) => job.succeed(),
        Err(error) => job.fail(error.message.clone()),
    }
    result
}

#[tauri::command]
pub fn qpcr_resize_plate(
    document: RunDocument,
    plate: PlateFormat,
) -> Result<RunDocument, MynxError> {
    mynx_qpcr::run_document::resize_plate(document, plate)
}

#[tauri::command]
pub fn qpcr_apply_plate_template(
    document: RunDocument,
    template: String,
) -> Result<RunDocument, MynxError> {
    mynx_qpcr::run_document::apply_plate_template(document, &template)
}

#[tauri::command]
pub async fn qpcr_export_run_to_table(
    document: RunDocument,
    channel: Option<String>,
) -> Result<SheetSnapshot, MynxError> {
    if channel.is_none()
        && document
            .wells
            .iter()
            .flat_map(|well| well.cq_channels.keys())
            .collect::<std::collections::HashSet<_>>()
            .len()
            > 1
    {
        return Err(MynxError::validation("请选择要导出的通道。"));
    }
    Ok(mynx_qpcr::export_to_sheet(&document, channel.as_deref()))
}

#[tauri::command]
pub async fn qpcr_calculate_run(
    document: RunDocument,
    channel: String,
    reference_gene: String,
    control_group: String,
    reference_channel: Option<String>,
) -> Result<RunCalculation, MynxError> {
    tauri::async_runtime::spawn_blocking(move || {
        mynx_qpcr::run_document::calculate_run_with_reference_channel(
            &document,
            &channel,
            reference_channel.as_deref().unwrap_or(&channel),
            &reference_gene,
            &control_group,
        )
    })
    .await
    .map_err(|error| MynxError::internal(error.to_string()))?
}

#[tauri::command]
pub async fn qpcr_calculate_experiment(
    experiment: QpcrExperimentDocument,
    channel: String,
    reference_gene: String,
    control_group: String,
    reference_channel: Option<String>,
) -> Result<RunCalculation, MynxError> {
    if experiment.plates.is_empty() {
        return Err(MynxError::validation("Add at least one plate before calculating."));
    }
    if experiment.plates.iter().any(|plate| plate.id.trim().is_empty()) {
        return Err(MynxError::validation("Every experiment plate needs an identifier."));
    }
    let documents = experiment
        .plates
        .into_iter()
        .map(|plate| plate.document)
        .collect::<Vec<_>>();
    tauri::async_runtime::spawn_blocking(move || {
        mynx_qpcr::run_document::calculate_experiment_with_reference_channel(
            &documents,
            &channel,
            reference_channel.as_deref().unwrap_or(&channel),
            &reference_gene,
            &control_group,
        )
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
