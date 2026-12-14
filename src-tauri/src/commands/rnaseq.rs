//! RNA-seq commands: config defaults/merge, counts import, engine runs with
//! ASCII staging + channel logs, and run-directory history operations.

use mynx_contracts::enrichr::{
    EnrichrDeExtractRequest, EnrichrDeExtractResult, EnrichrGenemapResult,
    EnrichrInspectListResult, EnrichrLibraryCatalog, EnrichrMatrixFileInfo,
    EnrichrMatrixImportResult, EnrichrPlotExportRequest, EnrichrPlotExportResult, EnrichrPortal,
    EnrichrRunRequest, EnrichrRunResult, EnrichrXlsxExportRequest,
};
use mynx_contracts::rnaseq::{
    DeSummaryRow, DeTableData, GeneExpressionData, HeatmapMatrixData, ImportData, ImportRequest,
    LocalEnrichRequest, LocalEnrichResult, LocalEnrichTerm, PcaPlotData, ResultFileItem,
    RnaSeqConfig, RunDirEntry, RunResult, RunStatus,
};
use mynx_contracts::task::{LogLine, MynxError, TaskKind};
use mynx_contracts::WIRE_VERSION;
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::State;

use crate::state::SharedState;

/// Default configuration (Rust is the single source of truth).
#[tauri::command]
pub async fn rnaseq_default_config() -> Result<RnaSeqConfig, MynxError> {
    Ok(RnaSeqConfig::default())
}

/// Deep-merge a historical params.json patch onto the default config.
#[tauri::command]
pub async fn rnaseq_merge_config(
    patch: serde_json::Value,
) -> Result<RnaSeqConfig, MynxError> {
    Ok(mynx_rnaseq::merge_params(&RnaSeqConfig::default(), &patch))
}

/// Import a counts matrix (csv/tsv/xlsx/featureCounts/htseq).
#[tauri::command]
pub async fn rnaseq_import_counts(
    request: ImportRequest,
) -> Result<ImportData, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::import_counts(request)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Run rnaseq_engine.R. Logs stream through the channel; the invoke promise
/// resolves with the terminal RunResult. Cancel via tasks_cancel.
#[tauri::command]
pub async fn rnaseq_run(
    app: tauri::AppHandle,
    state: State<'_, SharedState>,
    config: RnaSeqConfig,
    steps: Vec<String>,
    on_log: Channel<LogLine>,
) -> Result<RunResult, MynxError> {
    let app_state = state.inner().clone();
    let rscript = app_state.r.find_rscript();
    if rscript.is_empty() {
        return Err(MynxError::validation(
            "未找到 Rscript。请安装 R(https://cloud.r-project.org)并加入 PATH;程序也会自动扫描 C:\\Program Files\\R\\R-*",
        ));
    }

    // Every run gets its own folder: `auto` becomes a timestamped name, and an
    // explicit name must be one plain folder name inside the output base.
    let run_name = resolve_run_name(&config.run_name)?;

    // Resolve output base / run name with the legacy fallbacks (auto names
    // come from the engine runner).
    let output_base = if config.output_dir.trim().is_empty() {
        home_output_base()
    } else {
        config.output_dir.clone()
    };

    let script_path = resource_script_path(&app, "rnaseq_engine.R")?;
    let params = serde_json::to_value(&config)
        .map_err(|e| MynxError::internal(e.to_string()))?;
    let effective_steps = if steps.is_empty() {
        vec!["all".to_string()]
    } else {
        steps
    };
    reserve_run_destination(&output_base, &run_name, &effective_steps)?;

    let job = app_state
        .jobs
        .start(TaskKind::RnaseqRun, format!("RNA-seq {run_name}"));
    let token = job.token.clone();

    let log_sink: mynx_core::r::LogSink = Arc::new(move |level, message| {
        let line = LogLine { v: WIRE_VERSION, ts_ms: now_ms(), level, message };
        let _ = on_log.send(line);
    });

    let mut result = mynx_core::r::runner::run_engine(
        rscript,
        &params,
        &output_base,
        &run_name,
        effective_steps,
        &script_path,
        log_sink,
        &token,
    )
    .await;
    result.task_id = job.id;

    match result.status {
        mynx_contracts::rnaseq::RunStatus::Done => {
            job.succeed();
            app_state
                .settings
                .touch_output(&result.output_dir, TaskKind::RnaseqRun);
            app_state
                .settings
                .touch_project(&result.output_dir, "rnaseqRun");
        }
        mynx_contracts::rnaseq::RunStatus::Cancelled => job.mark_cancelled(),
        _ => job.fail(result_status_error(&result)),
    }
    Ok(result)
}

/// Cancel a running analysis.
#[tauri::command]
pub async fn rnaseq_cancel(state: State<'_, SharedState>, task_id: u64) -> Result<bool, MynxError> {
    Ok(state.jobs.cancel(task_id))
}

/// List run directories under the output base (newest first).
#[tauri::command]
pub async fn rnaseq_list_runs(
    output_base: String,
) -> Result<Vec<RunDirEntry>, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || mynx_rnaseq::list_run_dirs(&output_base));
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Load prepared/params.json from a run directory (legacy root fallback).
#[tauri::command]
pub async fn rnaseq_load_params(run_dir: String) -> Result<RnaSeqConfig, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::load_run_params(&run_dir)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Read DE/DE_summary.csv rows.
#[tauri::command]
pub async fn rnaseq_read_de_summary(
    run_dir: String,
) -> Result<Vec<DeSummaryRow>, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::read_de_summary(&run_dir)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Read full DE/DE_<comparison>.csv for interactive DEG exploration.
#[tauri::command]
pub async fn rnaseq_read_de_table(
    run_dir: String,
    comparison: String,
) -> Result<DeTableData, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::read_de_table(&run_dir, &comparison)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Read per-sample expression series for selected genes from a run directory.
#[tauri::command]
pub async fn rnaseq_read_gene_expression(
    run_dir: String,
    genes: Vec<String>,
) -> Result<GeneExpressionData, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::read_gene_expression(&run_dir, &genes)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Read interactive PCA coordinates + variance from a run directory.
#[tauri::command]
pub async fn rnaseq_read_pca_data(
    run_dir: String,
    job_name: String,
) -> Result<PcaPlotData, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::read_pca_data(&run_dir, &job_name)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Read interactive heatmap matrix + sample correlation from a run directory.
#[tauri::command]
pub async fn rnaseq_read_heatmap_data(
    run_dir: String,
    stem: String,
    max_rows: Option<u32>,
) -> Result<HeatmapMatrixData, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::read_heatmap_data(&run_dir, &stem, max_rows.map(|n| n as usize))
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// List result images/files in a run directory.
#[tauri::command]
pub async fn rnaseq_list_result_files(
    run_dir: String,
) -> Result<Vec<ResultFileItem>, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || mynx_rnaseq::list_result_files(&run_dir));
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

fn result_status_error(result: &RunResult) -> String {
    match result.status {
        mynx_contracts::rnaseq::RunStatus::Failed => {
            format!("分析失败(退出码 {})", result.exit_code)
        }
        _ => "任务未完成".to_string(),
    }
}

/// `<homeDir>/Mynx/rnaseq_runs` (legacy defaultOutputBase).
fn home_output_base() -> String {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    let mut path = std::path::PathBuf::from(home);
    path.push("Mynx");
    path.push("rnaseq_runs");
    path.to_string_lossy().into_owned()
}

/// Resolve a resource script path via the injected app handle.
fn resource_script_path(
    app: &tauri::AppHandle,
    script: &str,
) -> Result<String, MynxError> {
    use tauri::Manager;
    let dir = app
        .path()
        .resource_dir()
        .map_err(|e| MynxError::io(e.to_string()))?;
    let path = dir.join("r").join(script);
    Ok(dunce::simplified(&path).to_string_lossy().into_owned())
}

/// `auto` / empty → `run_YYYYMMDD_HHMMSS` (UTC; the frontend normally sends a
/// local-time name already). Explicit names are validated as a single folder
/// name so a run can never write outside the chosen output base.
fn resolve_run_name(raw: &str) -> Result<String, MynxError> {
    let name = raw.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("auto") {
        return Ok(auto_run_name(now_ms()));
    }
    let forbidden = |c: char| {
        matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    };
    if name.contains("..") || name.ends_with('.') || name.chars().any(forbidden) || name.chars().count() > 120 {
        return Err(MynxError::validation(format!(
            "运行名称“{name}”不可用：不能包含 / \\ : * ? \" < > | 或 ..，不能以点结尾，最长 120 个字符"
        )));
    }
    Ok(name.to_string())
}

fn reserve_run_destination(
    output_base: &str,
    run_name: &str,
    steps: &[String],
) -> Result<(), MynxError> {
    if !steps
        .iter()
        .any(|step| matches!(step.as_str(), "all" | "de"))
    {
        return Ok(());
    }
    let base_dir = std::path::Path::new(output_base);
    std::fs::create_dir_all(base_dir).map_err(|error| MynxError::io(error.to_string()))?;
    let run_dir = std::path::Path::new(output_base).join(run_name);
    match std::fs::create_dir(&run_dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(MynxError::validation(format!(
                "运行目录已存在或正在使用：{}。为避免新旧分析结果混合，请使用新的运行名称。",
                run_dir.display()
            )))
        }
        Err(error) => Err(MynxError::io(format!(
            "无法保留运行目录 {}：{error}",
            run_dir.display()
        ))),
    }
}

fn auto_run_name(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    format!(
        "run_{year:04}{month:02}{day:02}_{:02}{:02}{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Days since 1970-01-01 → (year, month, day) (H. Hinnant's civil algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod run_name_tests {
    use super::*;

    #[test]
    fn auto_names_are_timestamped_folders() {
        // 2026-11-23 01:53:07 UTC
        assert_eq!(auto_run_name(1_795_398_787_000), "run_20261123_015307");
        assert!(resolve_run_name("auto").unwrap().starts_with("run_"));
        assert!(resolve_run_name("  ").unwrap().starts_with("run_"));
    }

    #[test]
    fn explicit_names_stay_inside_the_output_base() {
        assert_eq!(resolve_run_name(" 实验 A ").unwrap(), "实验 A");
        for bad in ["..", "..\\outside", "a/b", "C:x", "name.", "a|b"] {
            assert!(resolve_run_name(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn full_analysis_rejects_existing_output_but_plot_only_reuse_is_allowed() {
        let base = std::env::temp_dir().join(format!("mynx_run_guard_{}", now_ms()));
        let run = base.join("existing");
        std::fs::create_dir_all(&run).unwrap();
        let base = base.to_string_lossy().into_owned();
        assert!(reserve_run_destination(&base, "existing", &["de".into()]).is_err());
        assert!(reserve_run_destination(&base, "existing", &["plots".into()]).is_ok());
        assert!(reserve_run_destination(&base, "new", &["de".into()]).is_ok());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn concurrent_analyses_cannot_reserve_the_same_run_directory() {
        let base = std::env::temp_dir().join(format!("mynx_run_race_{}", now_ms()));
        std::fs::create_dir_all(&base).unwrap();
        let base = base.to_string_lossy().into_owned();
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let workers: Vec<_> = (0..2)
            .map(|_| {
                let base = base.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    reserve_run_destination(&base, "same", &["de".into()]).is_ok()
                })
            })
            .collect();
        barrier.wait();
        let successes = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .filter(|success| *success)
            .count();
        assert_eq!(successes, 1);
        let _ = std::fs::remove_dir_all(base);
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Fetch full Enrichr / modEnrichr library catalog (`/datasetStatistics`, cached 24h).
#[tauri::command]
pub async fn rnaseq_enrichr_libraries(
    app: tauri::AppHandle,
    portal: EnrichrPortal,
    force_refresh: bool,
) -> Result<EnrichrLibraryCatalog, MynxError> {
    use tauri::Manager;
    let cache_dir = app.path().app_cache_dir().ok();
    mynx_rnaseq::enrichr::fetch_library_catalog(portal, cache_dir.as_deref(), force_refresh).await
}

/// Inspect an existing `userListId` via Enrichr `/view`.
#[tauri::command]
pub async fn rnaseq_enrichr_inspect_list(
    portal: EnrichrPortal,
    user_list_id: u64,
) -> Result<EnrichrInspectListResult, MynxError> {
    mynx_rnaseq::enrichr::inspect_user_list(portal, user_list_id).await
}

/// Reverse lookup terms containing a gene symbol via `/genemap`.
#[tauri::command]
pub async fn rnaseq_enrichr_genemap(
    portal: EnrichrPortal,
    gene: String,
) -> Result<EnrichrGenemapResult, MynxError> {
    mynx_rnaseq::enrichr::fetch_genemap(portal, &gene).await
}

/// Download official Enrichr TSV export to a user-picked file.
#[tauri::command]
pub async fn rnaseq_enrichr_export_official_tsv(
    portal: EnrichrPortal,
    user_list_id: u64,
    library: String,
    filename_stem: String,
    target_path: String,
) -> Result<bool, MynxError> {
    let content = mynx_rnaseq::enrichr::fetch_official_export_tsv(
        portal,
        user_list_id,
        &library,
        &filename_stem,
    )
    .await?;
    let join = tauri::async_runtime::spawn_blocking(move || {
        std::fs::write(&target_path, content)
            .map_err(|e| MynxError::io(format!("写入 Enrichr 官方结果文件失败: {e}")))?;
        Ok::<_, MynxError>(true)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Extract Up/Down DE lists, background genes, and `gene_clusters` from a run_dir.
#[tauri::command]
pub async fn rnaseq_enrichr_extract_de_clusters(
    request: EnrichrDeExtractRequest,
) -> Result<EnrichrDeExtractResult, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::enrichr::extract_de_clusters(request)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Run multi-cluster Enrichr / Speedrichr analysis with logs, progress, resume
/// cache, and cancellation.
#[tauri::command]
pub async fn rnaseq_enrichr_run(
    app: tauri::AppHandle,
    state: State<'_, SharedState>,
    request: EnrichrRunRequest,
    on_log: Channel<LogLine>,
) -> Result<EnrichrRunResult, MynxError> {
    use tauri::Manager;
    let app_state = state.inner().clone();
    let cache_dir = app.path().app_cache_dir().ok();
    let job = app_state.jobs.start(
        TaskKind::RnaseqEnrich,
        format!("Enrichr ({} clusters × {} libs)", request.clusters.len(), request.libraries.len()),
    );
    let task_id = job.id;
    let token = job.token.clone();

    let log_sink: mynx_rnaseq::enrichr::LogSink = Arc::new(move |level, message| {
        let line = LogLine { v: WIRE_VERSION, ts_ms: now_ms(), level, message };
        let _ = on_log.send(line);
    });
    let prog_state = app_state.clone();
    let progress_sink: mynx_rnaseq::enrichr::ProgressSink = Arc::new(move |frac| {
        prog_state.jobs.update(task_id, |r| {
            r.progress = Some(frac.clamp(0.0, 1.0));
        });
    });

    let result = mynx_rnaseq::enrichr::run_enrichment(
        request,
        task_id,
        log_sink,
        &token,
        cache_dir.as_deref(),
        Some(progress_sink),
    )
    .await;
    match result.status {
        RunStatus::Done => {
            if let Some(ref dir) = result.saved_dir {
                app_state.settings.touch_output(dir, TaskKind::RnaseqEnrich);
            }
            job.succeed();
        }
        RunStatus::Cancelled => job.mark_cancelled(),
        _ => job.fail(
            result
                .error
                .clone()
                .unwrap_or_else(|| "Enrichr 分析失败".to_string()),
        ),
    }
    Ok(result)
}

/// List `heatmap_*_matrix.csv` files under `<run_dir>/heatmap/`.
#[tauri::command]
pub async fn rnaseq_enrichr_list_matrix_files(
    run_dir: String,
) -> Result<Vec<EnrichrMatrixFileInfo>, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::enrichr::list_heatmap_matrix_files(&run_dir)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))
}

/// Parse a heatmap cluster matrix CSV (`gene_cluster` + `gene`) into clusters.
#[tauri::command]
pub async fn rnaseq_enrichr_import_matrix_csv(
    path: String,
) -> Result<EnrichrMatrixImportResult, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::enrichr::import_heatmap_matrix_csv(&path)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Export a styled multi-sheet Excel report (`README`, `Index`, per-cluster `TopN`/`All`, `Genes`).
#[tauri::command]
pub async fn rnaseq_enrichr_export_xlsx(
    app: tauri::AppHandle,
    mut request: EnrichrXlsxExportRequest,
) -> Result<bool, MynxError> {
    use tauri::Manager;
    let cache_dir = app.path().app_cache_dir().ok();
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::enrichr::hydrate_xlsx_request_from_cache(cache_dir.as_deref(), &mut request);
        mynx_rnaseq::enrichr_xlsx::write_enrichr_xlsx(&request)?;
        Ok::<_, MynxError>(true)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Load persisted enrichment run results from `<run_dir>/enrichment/latest.json`.
#[tauri::command]
pub async fn rnaseq_enrichr_load_latest(
    run_dir: String,
) -> Result<Option<EnrichrRunResult>, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        mynx_rnaseq::enrichr::load_latest_enrichment(&run_dir)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Export long enrichment table (CSV/TSV) or multi-cluster comparison CSV.
#[tauri::command]
pub async fn rnaseq_enrichr_export_table(
    result: EnrichrRunResult,
    target_path: String,
    comparison_mode: bool,
) -> Result<bool, MynxError> {
    let join = tauri::async_runtime::spawn_blocking(move || {
        let text = if comparison_mode {
            mynx_rnaseq::enrichr::build_cluster_comparison_csv(&result)
        } else {
            let sep = if target_path.to_lowercase().ends_with(".tsv")
                || target_path.to_lowercase().ends_with(".txt")
            {
                '\t'
            } else {
                ','
            };
            mynx_rnaseq::enrichr::build_long_enrichment_delimited(&result, sep)
        };
        std::fs::write(&target_path, text)
            .map_err(|e| MynxError::io(format!("写入导出表格失败: {e}")))?;
        Ok::<_, MynxError>(true)
    });
    join.await.map_err(|e| MynxError::internal(e.to_string()))?
}

/// Export publication-grade PDF / SVG / PNG plot via `rnaseq_enrichment_plot.R`.
#[tauri::command]
pub async fn rnaseq_enrichr_plot_r(
    app: tauri::AppHandle,
    state: State<'_, SharedState>,
    request: EnrichrPlotExportRequest,
    on_log: Channel<LogLine>,
) -> Result<EnrichrPlotExportResult, MynxError> {
    let app_state = state.inner().clone();
    let rscript = app_state.r.find_rscript();
    if rscript.is_empty() {
        return Err(MynxError::validation(
            "未找到 Rscript。请安装 R(https://cloud.r-project.org)并加入 PATH",
        ));
    }
    if request.output_dir.trim().is_empty() {
        return Err(MynxError::validation("输出目录不能为空"));
    }

    let script_path = resource_script_path(&app, "rnaseq_enrichment_plot.R")?;
    let job = app_state.jobs.start(
        TaskKind::RnaseqEnrichPlot,
        format!("Enrichr Plot: {}", request.file_stem),
    );
    let task_id = job.id;
    let token = job.token.clone();

    struct StageGuard(std::path::PathBuf);
    impl Drop for StageGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let stage_root = std::env::temp_dir().join(format!(".mynx-enrichr-plot-{task_id}-{}", now_ms()));
    if let Err(e) = std::fs::create_dir_all(&stage_root) {
        job.fail(e.to_string());
        return Err(MynxError::io(format!("创建临时目录失败: {e}")));
    }
    let stage_guard = StageGuard(stage_root.clone());
    let stage_out = stage_guard.0.join("out");
    if let Err(e) = std::fs::create_dir_all(&stage_out) {
        job.fail(e.to_string());
        return Err(MynxError::io(format!("创建临时输出目录失败: {e}")));
    }

    if request.file_stem.contains('/') || request.file_stem.contains('\\') || request.file_stem.contains("..") {
        job.fail("文件名不能包含路径分隔符或 ..");
        return Err(MynxError::validation("文件名不能包含路径分隔符或 .."));
    }

    let mut staged_req = request.clone();
    staged_req.output_dir = stage_out.to_string_lossy().into_owned();
    let params_path = stage_guard.0.join("params.json");
    let json = match serde_json::to_string_pretty(&staged_req) {
        Ok(j) => j,
        Err(e) => {
            job.fail(e.to_string());
            return Err(MynxError::internal(e.to_string()));
        }
    };
    if let Err(e) = std::fs::write(&params_path, json) {
        let msg = format!("写入临时参数文件失败: {e}");
        job.fail(&msg);
        return Err(MynxError::io(msg));
    }

    let log_sink: mynx_core::r::LogSink = Arc::new(move |level, message| {
        let line = LogLine { v: WIRE_VERSION, ts_ms: now_ms(), level, message };
        let _ = on_log.send(line);
    });

    let exit = mynx_core::r::runner::run_script(
        &rscript,
        &script_path,
        &params_path.to_string_lossy(),
        log_sink,
        &token,
    )
    .await;

    if exit.cancelled {
        job.mark_cancelled();
        return Ok(EnrichrPlotExportResult {
            v: WIRE_VERSION,
            task_id,
            status: RunStatus::Cancelled,
            files: Vec::new(),
            error: Some("已取消 R 富集出图".into()),
        });
    }
    if exit.code != 0 {
        let msg = format!("R 富集出图失败（退出码 {}）", exit.code);
        job.fail(&msg);
        return Ok(EnrichrPlotExportResult {
            v: WIRE_VERSION,
            task_id,
            status: RunStatus::Failed,
            files: Vec::new(),
            error: Some(msg),
        });
    }

    if let Err(e) = std::fs::create_dir_all(&request.output_dir) {
        let msg = format!("创建目标输出目录失败: {e}");
        job.fail(&msg);
        return Ok(EnrichrPlotExportResult {
            v: WIRE_VERSION,
            task_id,
            status: RunStatus::Failed,
            files: Vec::new(),
            error: Some(msg),
        });
    }

    let mut final_files = Vec::new();
    let entries = match std::fs::read_dir(&stage_out) {
        Ok(e) => e,
        Err(e) => {
            let msg = format!("读取临时输出目录失败: {e}");
            job.fail(&msg);
            return Ok(EnrichrPlotExportResult {
                v: WIRE_VERSION,
                task_id,
                status: RunStatus::Failed,
                files: Vec::new(),
                error: Some(msg),
            });
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                let msg = format!("遍历临时输出目录失败: {e}");
                job.fail(&msg);
                return Ok(EnrichrPlotExportResult {
                    v: WIRE_VERSION,
                    task_id,
                    status: RunStatus::Failed,
                    files: Vec::new(),
                    error: Some(msg),
                });
            }
        };
        let src = entry.path();
        if src.is_file() {
            let dst = std::path::Path::new(&request.output_dir).join(entry.file_name());
            if let Err(e) = std::fs::copy(&src, &dst) {
                let msg = format!("复制输出文件 {} 失败: {e}", dst.display());
                job.fail(&msg);
                return Ok(EnrichrPlotExportResult {
                    v: WIRE_VERSION,
                    task_id,
                    status: RunStatus::Failed,
                    files: Vec::new(),
                    error: Some(msg),
                });
            }
            final_files.push(dst.to_string_lossy().into_owned());
        }
    }
    final_files.sort();
    app_state
        .settings
        .touch_output(&request.output_dir, TaskKind::RnaseqEnrichPlot);
    job.succeed();

    Ok(EnrichrPlotExportResult {
        v: WIRE_VERSION,
        task_id,
        status: RunStatus::Done,
        files: final_files,
        error: None,
    })
}

/// Run local offline clusterProfiler ORA or GSEA via `rnaseq_enrichment_plot.R`
/// (`task = "local_enrich"`). Reads `<run_dir>/DE/DE_<comparison>.csv`, writes
/// results into `<run_dir>/enrichment_local/` and returns structured terms + plot paths.
#[tauri::command]
pub async fn rnaseq_local_enrich_run(
    app: tauri::AppHandle,
    state: State<'_, SharedState>,
    request: LocalEnrichRequest,
    on_log: Channel<LogLine>,
) -> Result<LocalEnrichResult, MynxError> {
    let app_state = state.inner().clone();
    let rscript = app_state.r.find_rscript();
    if rscript.is_empty() {
        return Err(MynxError::validation(
            "未找到 Rscript。请安装 R(https://cloud.r-project.org)并加入 PATH",
        ));
    }
    let cmp = request.comparison.trim();
    if cmp.is_empty() || cmp.contains('/') || cmp.contains('\\') || cmp.contains("..") {
        return Err(MynxError::validation("无效的比较名称"));
    }
    let run_path = std::path::Path::new(request.run_dir.trim());
    if !run_path.is_absolute() || !run_path.is_dir() {
        return Err(MynxError::validation("请先运行或加载有效的 RNA-seq 结果目录"));
    }
    let de_csv = run_path.join("DE").join(format!("DE_{cmp}.csv"));
    if !de_csv.is_file() {
        return Err(MynxError::not_found(format!(
            "未找到差异结果文件：{}",
            de_csv.display()
        )));
    }
    let comparison_method = mynx_rnaseq::read_de_summary(&request.run_dir)
        .ok()
        .and_then(|rows| rows.into_iter().find(|row| row.comparison == cmp))
        .map(|row| row.method);

    let script_path = resource_script_path(&app, "rnaseq_enrichment_plot.R")?;
    let mode_tag = match request.mode {
        mynx_contracts::rnaseq::LocalEnrichMode::Ora => "ORA",
        mynx_contracts::rnaseq::LocalEnrichMode::Gsea => "GSEA",
    };
    let job = app_state.jobs.start(
        TaskKind::RnaseqEnrich,
        format!("Local {mode_tag}: {cmp}"),
    );
    let task_id = job.id;
    let token = job.token.clone();

    struct StageGuard(std::path::PathBuf);
    impl Drop for StageGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let stage_root = std::env::temp_dir().join(format!(".mynx-local-enrich-{task_id}-{}", now_ms()));
    if let Err(e) = std::fs::create_dir_all(&stage_root) {
        job.fail(e.to_string());
        return Err(MynxError::io(format!("创建临时目录失败: {e}")));
    }
    let stage_guard = StageGuard(stage_root.clone());
    let stage_out = stage_guard.0.join("out");
    let stage_de = stage_guard.0.join("de_input.csv");
    if let Err(e) = std::fs::create_dir_all(&stage_out)
        .and_then(|_| std::fs::copy(&de_csv, &stage_de).map(|_| ()))
    {
        job.fail(e.to_string());
        return Err(MynxError::io(format!("准备临时文件失败: {e}")));
    }

    let payload = serde_json::json!({
        "task": "local_enrich",
        "mode": request.mode,
        "deCsv": stage_de.to_string_lossy(),
        "sourceDeCsv": de_csv.to_string_lossy(),
        "outputDir": stage_out.to_string_lossy(),
        "comparison": cmp,
        "organism": request.organism,
        "databases": request.databases,
        "direction": request.direction,
        "pvalueCutoff": request.pvalue_cutoff,
        "qvalueCutoff": request.qvalue_cutoff,
        "topN": request.top_n,
        "geneIdType": request.gene_id_type,
        "rankMetric": request.rank_metric.as_deref().unwrap_or("stat"),
        "analysisMethod": comparison_method,
        "minGsSize": request.min_gs_size.unwrap_or(15),
        "maxGsSize": request.max_gs_size.unwrap_or(500),
    });
    let params_path = stage_guard.0.join("params.json");
    let json = match serde_json::to_string_pretty(&payload) {
        Ok(j) => j,
        Err(e) => {
            job.fail(e.to_string());
            return Err(MynxError::internal(e.to_string()));
        }
    };
    if let Err(e) = std::fs::write(&params_path, json) {
        let msg = format!("写入临时参数失败: {e}");
        job.fail(&msg);
        return Err(MynxError::io(msg));
    }

    let log_sink: mynx_core::r::LogSink = Arc::new(move |level, message| {
        let line = LogLine { v: WIRE_VERSION, ts_ms: now_ms(), level, message };
        let _ = on_log.send(line);
    });

    let exit = mynx_core::r::runner::run_script(
        &rscript,
        &script_path,
        &params_path.to_string_lossy(),
        log_sink,
        &token,
    )
    .await;

    if exit.cancelled {
        job.mark_cancelled();
        return Ok(LocalEnrichResult {
            v: WIRE_VERSION,
            task_id,
            status: RunStatus::Cancelled,
            mode: request.mode,
            comparison: cmp.to_string(),
            organism: request.organism,
            saved_dir: None,
            terms: Vec::new(),
            plot_files: Vec::new(),
            error: Some("已取消本地富集分析".into()),
        });
    }
    if exit.code != 0 {
        let msg = format!("本地 {mode_tag} 富集失败（退出码 {}），请查看日志", exit.code);
        job.fail(&msg);
        return Ok(LocalEnrichResult {
            v: WIRE_VERSION,
            task_id,
            status: RunStatus::Failed,
            mode: request.mode,
            comparison: cmp.to_string(),
            organism: request.organism,
            saved_dir: None,
            terms: Vec::new(),
            plot_files: Vec::new(),
            error: Some(msg),
        });
    }

    let output_parent = run_path
        .join("enrichment_local")
        .join(format!("{}_{}", mode_tag.to_lowercase(), cmp));
    if let Err(e) = std::fs::create_dir_all(&output_parent) {
        job.fail(e.to_string());
        return Err(MynxError::io(format!("创建本地富集目录失败: {e}")));
    }
    let revision = format!("analysis_{}_{}", now_ms(), task_id);
    let target_dir = output_parent.join(&revision);
    let staged_target = output_parent.join(format!(".{revision}.tmp"));
    if let Err(e) = std::fs::create_dir(&staged_target) {
        job.fail(e.to_string());
        return Err(MynxError::io(format!("创建本地富集暂存目录失败: {e}")));
    }

    let mut plot_files = Vec::new();
    let mut terms: Vec<LocalEnrichTerm> = Vec::new();
    let entries = match std::fs::read_dir(&stage_out) {
        Ok(entries) => entries,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staged_target);
            job.fail(e.to_string());
            return Err(MynxError::io(format!("读取本地富集产物失败: {e}")));
        }
    };
    let mut has_analysis_record = false;
    let mut has_terms_file = false;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&staged_target);
                job.fail(e.to_string());
                return Err(MynxError::io(format!("读取本地富集产物失败: {e}")));
            }
        };
        let src = entry.path();
        if !src.is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().into_owned();
        if fname == "analysis.json" {
            has_analysis_record = true;
        }
        if fname == "terms.json" {
            has_terms_file = true;
            let txt = match std::fs::read_to_string(&src) {
                Ok(txt) => txt,
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&staged_target);
                    job.fail(e.to_string());
                    return Err(MynxError::io(format!("读取本地富集结果表失败: {e}")));
                }
            };
            terms = match serde_json::from_str::<Vec<LocalEnrichTerm>>(&txt) {
                Ok(terms) => terms,
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&staged_target);
                    job.fail(e.to_string());
                    return Err(MynxError::io(format!("解析本地富集结果表失败: {e}")));
                }
            };
        }
        let dst = staged_target.join(&fname);
        if let Err(e) = std::fs::copy(&src, &dst) {
            let _ = std::fs::remove_dir_all(&staged_target);
            job.fail(e.to_string());
            return Err(MynxError::io(format!("保存本地富集产物失败: {e}")));
        }
        let low = fname.to_ascii_lowercase();
        if low.ends_with(".png") || low.ends_with(".svg") || low.ends_with(".pdf") {
            plot_files.push(target_dir.join(&fname).to_string_lossy().into_owned());
        }
    }
    if !has_analysis_record || !has_terms_file {
        let _ = std::fs::remove_dir_all(&staged_target);
        let msg = "本地富集缺少 analysis.json 或 terms.json，已拒绝保存不完整结果";
        job.fail(msg);
        return Err(MynxError::internal(msg));
    }
    if let Err(e) = std::fs::rename(&staged_target, &target_dir) {
        let _ = std::fs::remove_dir_all(&staged_target);
        job.fail(e.to_string());
        return Err(MynxError::io(format!("提交本地富集结果目录失败: {e}")));
    }
    plot_files.sort();
    let saved_str = target_dir.to_string_lossy().into_owned();
    app_state.settings.touch_output(&saved_str, TaskKind::RnaseqEnrich);
    job.succeed();

    Ok(LocalEnrichResult {
        v: WIRE_VERSION,
        task_id,
        status: RunStatus::Done,
        mode: request.mode,
        comparison: cmp.to_string(),
        organism: request.organism,
        saved_dir: Some(saved_str),
        terms,
        plot_files,
        error: None,
    })
}
