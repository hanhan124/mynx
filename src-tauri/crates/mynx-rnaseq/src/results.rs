//! Run-directory layer — port of `src/lib/rnaseq/results.ts` (scanning,
//! params restore, DE summary) plus the `defaults.ts` deep-merge used to
//! restore configs from history. The fs-plugin reads are replaced by direct
//! `std::fs` access.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;

use mynx_contracts::rnaseq::{
    DeGeneRow, DeSummaryRow, DeTableData, GeneExpressionData, GeneExpressionSample,
    GeneExpressionSeries, HeatmapMatrixData, HeatmapMatrixRow, PcaPlotData, PcaPlotPoint,
    ResultFileItem, RnaSeqConfig, RunDirEntry,
};
use mynx_contracts::task::{ErrorCode, MynxError};
use mynx_contracts::WIRE_VERSION;
use serde_json::Value;

use crate::io::{join_path, mtime_ms};
use crate::matrix::{detect_delimiter, parse_delimited};

/// Run directories produced by the engine (reference-script QC/DEG layout).
pub const RESULT_IMAGE_DIRS: [&str; 8] = [
    "heatmap",
    "plots",
    "QC",
    "PCA",
    "MA",
    "DEG",
    "expression",
    "overlap",
];

fn dir_exists(path: &str) -> bool {
    fs::metadata(path).map(|metadata| metadata.is_dir()).unwrap_or(false)
}

fn file_exists(path: &str) -> bool {
    fs::metadata(path).map(|metadata| metadata.is_file()).unwrap_or(false)
}

/// JS `localeCompare` approximation for the ASCII file/dir names the engine
/// produces: case-insensitive primary comparison, byte order tiebreak (so
/// uppercase sorts before lowercase, like the ICU tertiary level).
fn locale_cmp(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

// ── run-dir scanning ────────────────────────────────────────────────────────

/// A completed or partial engine directory, including runs cancelled before
/// the first figure or DE result was written.
pub fn is_run_dir(path: &str) -> bool {
    if path.trim().is_empty() {
        return false;
    }
    RESULT_IMAGE_DIRS
        .iter()
        .chain(["DE", "data", "logs", "prepared"].iter())
        .any(|dir| dir_exists(&join_path(&[path, dir])))
}

/// A DE folder alone does not prove that analysis completed. Require a
/// readable summary row and its comparison table before advertising DE.
pub fn has_de_result(run_dir: &str) -> bool {
    if run_dir.trim().is_empty() {
        return false;
    }
    let de_dir = join_path(&[run_dir, "DE"]);
    read_de_summary(run_dir).is_ok_and(|rows| {
        rows.iter().any(|row| {
            let comparison = row.comparison.trim();
            !comparison.is_empty()
                && !comparison.contains('/')
                && !comparison.contains('\\')
                && !comparison.contains("..")
                && file_exists(&join_path(&[
                    &de_dir,
                    &format!("DE_{comparison}.csv"),
                ]))
        })
    })
}

/// prepared/params.json (or the legacy root params.json) exists.
fn params_file_exists(run_dir: &str) -> bool {
    file_exists(&join_path(&[run_dir, "prepared", "params.json"]))
        || file_exists(&join_path(&[run_dir, "params.json"]))
}

/// `listRunDirs`: run directories under the output base, newest first.
/// Unreadable bases yield an empty list; ties on mtime break by name so the
/// order is deterministic.
pub fn list_run_dirs(output_base: &str) -> Result<Vec<RunDirEntry>, MynxError> {
    let entries = match fs::read_dir(output_base) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(MynxError::io(format!("无法读取 RNA-seq 结果目录 {output_base}: {error}"))),
    };
    let mut runs: Vec<(String, String, i64)> = Vec::new(); // (path, name, mtime)
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = join_path(&[output_base, &name]);
        if !is_run_dir(&path) {
            continue;
        }
        runs.push((path, name, mtime_ms(&metadata)));
    }
    runs.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| locale_cmp(&a.1, &b.1)));
    Ok(runs.into_iter()
        .map(|(path, name, mtime)| RunDirEntry {
            v: WIRE_VERSION,
            has_de: has_de_result(&path),
            has_params: params_file_exists(&path),
            path,
            name,
            mtime_ms: mtime,
        })
        .collect())
}

// ── params restore (defaults.ts deepMerge) ──────────────────────────────────

/// Exact port of defaults.ts `deepMerge` on JSON values:
///   - array base: an array patch replaces it wholesale, anything else keeps it;
///   - object base: non-object patches (null / array / scalar) keep the base,
///     object patches merge recursively — keys unknown to the base are inserted
///     as-is, null patch values keep the existing value (in JS, `undefined`
///     patch keys are skipped and null falls through `?? base`);
///   - scalar base: null patches keep the base, anything else replaces it.
pub(crate) fn deep_merge(base: &Value, patch: &Value) -> Value {
    match base {
        Value::Array(_) => {
            if patch.is_array() {
                patch.clone()
            } else {
                base.clone()
            }
        }
        Value::Object(base_map) => {
            let patch_map = match patch {
                Value::Object(map) => map,
                _ => return base.clone(),
            };
            let mut merged = base_map.clone();
            for (key, value) in patch_map {
                let next = match merged.get(key) {
                    Some(existing) => {
                        if value.is_null() {
                            existing.clone()
                        } else {
                            deep_merge(existing, value)
                        }
                    }
                    None => value.clone(),
                };
                merged.insert(key.clone(), next);
            }
            Value::Object(merged)
        }
        _ => {
            if patch.is_null() {
                base.clone()
            } else {
                patch.clone()
            }
        }
    }
}

/// Restores a config from raw history params: strips the runtime `steps`
/// field (step/run state is never restored), deep-merges over the default
/// config and deserializes. When the merged JSON no longer fits
/// `RnaSeqConfig` (e.g. a wrong-typed legacy field), the defaults are kept.
fn restore_config_checked(params: &Value) -> Result<RnaSeqConfig, MynxError> {
    let mut rest = params.clone();
    if let Value::Object(map) = &mut rest {
        map.remove("steps");
    }
    let defaults = serde_json::to_value(RnaSeqConfig::default())
        .map_err(|error| MynxError::internal(format!("无法序列化 RNA-seq 默认配置: {error}")))?;
    let merged = deep_merge(&defaults, &rest);
    serde_json::from_value(merged)
        .map_err(|error| MynxError::validation(format!("历史 RNA-seq 参数字段无效: {error}")))
}

fn restore_config(params: &Value) -> RnaSeqConfig {
    restore_config_checked(params).unwrap_or_default()
}

/// `loadRunParams` with the legacy fallback: reads `prepared/params.json`
/// (written by the runner) and falls back to the root-level `params.json`
/// kept by old run layouts. The parsed params are restored into a
/// fully-populated `RnaSeqConfig` (defaults fill missing fields).
pub fn load_run_params(run_dir: &str) -> Result<RnaSeqConfig, MynxError> {
    let candidates: [(&[&str], &str); 2] = [
        (&["prepared", "params.json"], "prepared/params.json"),
        (&["params.json"], "params.json"),
    ];
    let mut errors = Vec::new();
    let mut all_candidates_missing = true;
    for (parts, label) in candidates {
        let path = match canonical_run_file(run_dir, parts) {
            Ok(path) => path,
            Err(error) => {
                all_candidates_missing &= error.code == ErrorCode::NotFound;
                errors.push(format!("{label}: {}", error.message));
                continue;
            }
        };
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                all_candidates_missing &= error.kind() == std::io::ErrorKind::NotFound;
                errors.push(format!("{label}: {error}"));
                continue;
            }
        };
        let params: Value = match serde_json::from_str(&text) {
            Ok(params) => params,
            Err(error) => {
                all_candidates_missing = false;
                errors.push(format!("{label}: JSON 解析失败: {error}"));
                continue;
            }
        };
        match restore_config_checked(&params) {
            Ok(config) => return Ok(config),
            Err(error) => {
                all_candidates_missing = false;
                errors.push(format!("{label}: {}", error.message));
            }
        }
    }
    if all_candidates_missing {
        return Err(MynxError::not_found(format!(
            "RNA-seq 运行目录中没有历史参数文件: {run_dir}"
        )));
    }
    Err(MynxError::validation(format!(
        "无法读取有效的历史 RNA-seq 参数: {}",
        errors.join("; ")
    )))
}

/// `merge_params`: deep-merges a params patch over a base config (defaults.ts
/// `deepMerge` semantics) and deserializes the result — serde defaults fill
/// the gaps. If the merged JSON no longer fits `RnaSeqConfig`, the base
/// config is returned unchanged.
pub fn merge_params(base: &RnaSeqConfig, patch: &Value) -> RnaSeqConfig {
    let Ok(base_json) = serde_json::to_value(base) else {
        return base.clone();
    };
    let merged = deep_merge(&base_json, patch);
    serde_json::from_value(merged).unwrap_or_else(|_| base.clone())
}

/// `mergeRunParams`: restores a config from history params — merges the patch
/// over the DEFAULT config (steps stripped), then applies the current
/// output_dir and the run_name fallback.
pub fn merge_run_params(config: &RnaSeqConfig, params: &Value) -> RnaSeqConfig {
    let mut merged = restore_config(params);
    merged.output_dir = config.output_dir.clone();
    if !config.run_name.is_empty() {
        merged.run_name = config.run_name.clone();
    }
    merged
}

// ── DE results ──────────────────────────────────────────────────────────────

/// `parseCsvText`: delimited text → row maps keyed by (BOM-stripped, trimmed)
/// headers; blank rows are dropped.
fn parse_csv_text(text: &str) -> Vec<HashMap<String, String>> {
    let delimiter = detect_delimiter(text);
    let rows = parse_delimited(text, delimiter);
    if rows.is_empty() {
        return Vec::new();
    }
    let headers: Vec<String> = rows[0]
        .iter()
        .map(|header| {
            header
                .trim()
                .trim_start_matches('\u{feff}')
                .to_string()
        })
        .collect();
    rows.into_iter()
        .skip(1)
        .filter(|row| row.iter().any(|cell| !cell.trim().is_empty()))
        .map(|row| {
            let mut object: HashMap<String, String> = HashMap::new();
            for (header, cell) in headers.iter().zip(row.iter()) {
                object.insert(header.clone(), cell.trim().to_string());
            }
            object
        })
        .collect()
}

fn normalized_headers(row: &[String]) -> Vec<String> {
    row.iter()
        .enumerate()
        .map(|(index, header)| {
            let header = header.trim();
            if index == 0 {
                header.trim_start_matches('\u{feff}').to_string()
            } else {
                header.to_string()
            }
        })
        .collect()
}

fn validate_unique_headers(headers: &[String]) -> Result<(), MynxError> {
    let mut seen = std::collections::HashSet::new();
    for header in headers.iter().filter(|header| !header.is_empty()) {
        if !seen.insert(header) {
            return Err(MynxError::validation(format!("结果文件包含重复列名: {header}")));
        }
    }
    Ok(())
}

fn validate_record_widths(rows: &[Vec<String>], context: &str) -> Result<(), MynxError> {
    let Some(header) = rows.first() else {
        return Ok(());
    };
    for (index, row) in rows.iter().enumerate().skip(1) {
        if row.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        if row.len() != header.len() {
            return Err(MynxError::validation(format!(
                "{context}第 {} 行包含 {} 个字段，表头有 {} 列",
                index + 1,
                row.len(),
                header.len()
            )));
        }
    }
    Ok(())
}

fn canonical_run_file(run_dir: &str, parts: &[&str]) -> Result<std::path::PathBuf, MynxError> {
    let raw = std::path::Path::new(run_dir);
    if !raw.is_absolute() {
        return Err(MynxError::validation("run 目录必须为绝对路径"));
    }
    let run_path = fs::canonicalize(raw)
        .map_err(|e| MynxError::not_found(format!("run 目录不存在: {e}")))?;
    let joined = parts.iter().fold(run_path.clone(), |path, part| path.join(part));
    let canonical = fs::canonicalize(&joined).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            MynxError::not_found(format!("结果文件不存在: {}", joined.display()))
        } else {
            MynxError::io(format!("无法读取结果文件 {}: {error}", joined.display()))
        }
    })?;
    if !canonical.starts_with(&run_path) {
        return Err(MynxError::validation("结果文件路径超出 run 目录"));
    }
    Ok(canonical)
}

fn find_column(headers: &[String], aliases: &[&str], label: &str) -> Result<usize, MynxError> {
    let matches: Vec<usize> = headers
        .iter()
        .enumerate()
        .filter_map(|(index, header)| aliases.contains(&header.as_str()).then_some(index))
        .collect();
    match matches.as_slice() {
        [index] => Ok(*index),
        [] => Err(MynxError::validation(format!("DE 结果缺少必需列: {label}"))),
        _ => Err(MynxError::validation(format!("DE 结果包含多个 {label} 候选列"))),
    }
}

fn text_field(row: &HashMap<String, String>, key: &str) -> String {
    row.get(key).cloned().unwrap_or_default()
}

/// `Number(x) || 0` — unparsable/zero fields collapse to 0; negatives clamp to
/// 0 through the saturating u32 cast (DE summaries never carry them).
fn number_field_u32(row: &HashMap<String, String>, key: &str) -> u32 {
    let parsed = row
        .get(key)
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite());
    match parsed {
        Some(value) if value != 0.0 => value as u32,
        _ => 0,
    }
}

fn number_field_f64(row: &HashMap<String, String>, key: &str) -> f64 {
    let parsed = row
        .get(key)
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite());
    match parsed {
        Some(value) if value != 0.0 => value,
        _ => 0.0,
    }
}

/// `readDeSummary`: DE/DE_summary.csv rows. Missing/empty file → not-found
/// error (the legacy API returned null for both).
pub fn read_de_summary(run_dir: &str) -> Result<Vec<DeSummaryRow>, MynxError> {
    let path = canonical_run_file(run_dir, &["DE", "DE_summary.csv"])?;
    let text = fs::read_to_string(&path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            MynxError::not_found(format!("DE_summary.csv not found: {}", path.display()))
        } else {
            MynxError::io(format!("无法读取 DE_summary.csv {}: {error}", path.display()))
        }
    })?;
    let parsed = parse_delimited(&text, detect_delimiter(&text));
    validate_record_widths(&parsed, "DE_summary.csv ")?;
    let headers = parsed
        .first()
        .map(|row| normalized_headers(row))
        .unwrap_or_default();
    validate_unique_headers(&headers)?;
    let rows = parse_csv_text(&text);
    if rows.is_empty() {
        return Err(MynxError::not_found(format!(
            "DE_summary.csv is empty: {}",
            path.display()
        )));
    }
    Ok(rows
        .iter()
        .map(|row| DeSummaryRow {
            v: WIRE_VERSION,
            comparison: text_field(row, "comparison"),
            case: text_field(row, "case"),
            control: text_field(row, "control"),
            n_case: number_field_u32(row, "n_case"),
            n_control: number_field_u32(row, "n_control"),
            path: text_field(row, "path"),
            method: text_field(row, "method"),
            genes_tested: number_field_u32(row, "genes_tested"),
            padj_cutoff: number_field_f64(row, "padj_cutoff"),
            log2fc_cutoff: number_field_f64(row, "log2fc_cutoff"),
            up: number_field_u32(row, "Up"),
            down: number_field_u32(row, "Down"),
        })
        .collect())
}

fn optional_number_field(row: &HashMap<String, String>, key: &str) -> Option<f64> {
    row.get(key)
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
}

/// Read full `DE/DE_<comparison>.csv` for interactive exploration (volcano/MA/table).
pub fn read_de_table(run_dir: &str, comparison: &str) -> Result<DeTableData, MynxError> {
    let cmp = comparison.trim();
    if cmp.is_empty() || cmp.contains('/') || cmp.contains('\\') || cmp.contains("..") {
        return Err(MynxError::validation("无效的比较名称"));
    }
    let de_path = canonical_run_file(run_dir, &["DE", &format!("DE_{cmp}.csv")])?;
    let text = fs::read_to_string(&de_path)
        .map_err(|_| MynxError::not_found(format!("DE 结果文件不存在: {}", de_path.display())))?;

    let mut padj_cutoff = 0.05;
    let mut log2fc_cutoff = 1.0;
    let mut control_label = "Control".to_string();
    let mut case_label = "Case".to_string();
    if let Ok(summary_rows) = read_de_summary(run_dir) {
        if let Some(found) = summary_rows.into_iter().find(|r| r.comparison == cmp) {
            if found.padj_cutoff > 0.0 {
                padj_cutoff = found.padj_cutoff;
            }
            if found.log2fc_cutoff >= 0.0 {
                log2fc_cutoff = found.log2fc_cutoff;
            }
            if !found.control.is_empty() {
                control_label = found.control;
            }
            if !found.case.is_empty() {
                case_label = found.case;
            }
        }
    }

    let delimiter = detect_delimiter(&text);
    let parsed_rows = parse_delimited(&text, delimiter);
    if parsed_rows.is_empty() {
        return Err(MynxError::validation("DE 结果文件缺少表头"));
    }
    validate_record_widths(&parsed_rows, "DE 结果 ")?;

    let headers = normalized_headers(&parsed_rows[0]);
    validate_unique_headers(&headers)?;

    let col_idx = |name: &str| headers.iter().position(|h| h == name);
    let i_gene = find_column(&headers, &["gene", "Gene", "gene_id", "GeneID", "id"], "gene")?;
    let i_ave = col_idx("ave_expr");
    let i_lfc = find_column(
        &headers,
        &["log2FC", "log2FoldChange", "logFC", "fold_change"],
        "log2FC",
    )?;
    let i_lfc_raw = col_idx("log2FC_unshrunk");
    let i_pval = find_column(&headers, &["pvalue", "P.Value", "PValue", "P.value"], "pvalue")?;
    let i_padj = find_column(
        &headers,
        &["padj", "adj.P.Val", "FDR", "qvalue"],
        "padj",
    )?;
    let i_reg = col_idx("regulation");

    // Mean expression columns written by rnaseq_engine.R:
    // `mean_normalized_count_<control>`, `mean_normalized_count_<case>` or `mean_cpm_*`.
    let mean_cols: Vec<usize> = headers
        .iter()
        .enumerate()
        .filter(|(_, h)| h.starts_with("mean_normalized_count_") || h.starts_with("mean_cpm_"))
        .map(|(idx, _)| idx)
        .collect();
    let i_mean_ctrl = mean_cols.first().copied();
    let i_mean_case = mean_cols.get(1).copied();

    let parse_f64 = |row: &[String], idx: Option<usize>| -> Option<f64> {
        let s = row.get(idx?)?.trim();
        if s.is_empty() || s.eq_ignore_ascii_case("NA") || s.eq_ignore_ascii_case("NaN") {
            return None;
        }
        s.parse::<f64>().ok().filter(|v| v.is_finite())
    };

    let mut rows = Vec::with_capacity(parsed_rows.len().saturating_sub(1));
    for raw in parsed_rows.into_iter().skip(1) {
        let gene = raw.get(i_gene).map(|s| s.trim()).unwrap_or("");
        if gene.is_empty() {
            continue;
        }
        let ave_expr = parse_f64(&raw, i_ave).unwrap_or(0.0);
        let log2_fc_opt = parse_f64(&raw, Some(i_lfc));
        let log2_fc_unshrunk = parse_f64(&raw, i_lfc_raw);
        let pvalue = parse_f64(&raw, Some(i_pval));
        let padj = parse_f64(&raw, Some(i_padj));
        let Some(log2_fc) = log2_fc_opt else {
            // DESeq2 在全局建模或 filter=none 时会对未检验的全零基因输出 log2FC=NA, pvalue=NA, padj=NA，属合法未检验行
            if pvalue.is_none() && padj.is_none() {
                continue;
            }
            return Err(MynxError::validation(format!(
                "DE 结果基因 {gene} 缺少有效的 log2FC 数值"
            )));
        };
        let regulation = i_reg
            .and_then(|idx| raw.get(idx))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "NS".to_string());
        rows.push(DeGeneRow {
            gene: gene.to_string(),
            ave_expr,
            log2_fc,
            log2_fc_unshrunk,
            pvalue,
            padj,
            regulation,
            mean_control: parse_f64(&raw, i_mean_ctrl),
            mean_case: parse_f64(&raw, i_mean_case),
        });
    }

    let total_rows = rows.len() as u32;
    Ok(DeTableData {
        v: WIRE_VERSION,
        comparison: cmp.to_string(),
        total_rows,
        padj_cutoff,
        log2fc_cutoff,
        control_label,
        case_label,
        rows,
    })
}

/// Read per-sample expression (raw count, CPM, log2(CPM+1)) for selected genes
/// from `<run_dir>/data/counts_clean_integer.csv` + `sample_table.csv`.
pub fn read_gene_expression(
    run_dir: &str,
    genes: &[String],
) -> Result<GeneExpressionData, MynxError> {
    let run_path = {
        let raw = std::path::Path::new(run_dir);
        if !raw.is_absolute() {
            return Err(MynxError::validation("run 目录必须为绝对路径"));
        }
        fs::canonicalize(raw)
            .map_err(|e| MynxError::not_found(format!("run 目录不存在: {e}")))?
    };

    let targets: Vec<String> = genes
        .iter()
        .map(|g| g.trim().to_string())
        .filter(|g| !g.is_empty())
        .collect();
    if targets.is_empty() {
        return Ok(GeneExpressionData { v: WIRE_VERSION, series: Vec::new() });
    }

    let mut sample_group: HashMap<String, String> = HashMap::new();
    let mut sample_order: Vec<String> = Vec::new();
    let sample_table_path = run_path.join("data").join("sample_table.csv");
    if sample_table_path.exists() {
        let canonical = canonical_run_file(run_dir, &["data", "sample_table.csv"])?;
        let st_text = fs::read_to_string(&canonical)
            .map_err(|e| MynxError::io(format!("无法读取样本表 {}: {e}", canonical.display())))?;
        let st_rows = parse_delimited(&st_text, detect_delimiter(&st_text));
        validate_record_widths(&st_rows, "样本表 ")?;
        let st_headers = st_rows
            .first()
            .map(|row| normalized_headers(row))
            .unwrap_or_default();
        validate_unique_headers(&st_headers)?;
        let sample_idx = st_headers
            .iter()
            .position(|header| header == "sample")
            .ok_or_else(|| MynxError::validation("样本表缺少 sample 列"))?;
        let group_idx = st_headers
            .iter()
            .position(|header| header == "group")
            .ok_or_else(|| MynxError::validation("样本表缺少 group 列"))?;
        let mut seen_samples = std::collections::HashSet::new();
        for row in st_rows.iter().skip(1) {
            if row.iter().all(|cell| cell.trim().is_empty()) {
                continue;
            }
            let sample = row.get(sample_idx).map(|s| s.trim()).unwrap_or("");
            if !sample.is_empty() {
                if !seen_samples.insert(sample.to_string()) {
                    return Err(MynxError::validation(format!(
                        "样本表包含重复样本「{sample}」"
                    )));
                }
                let group = row.get(group_idx).map(|s| s.trim()).unwrap_or("").to_string();
                sample_order.push(sample.to_string());
                sample_group.insert(sample.to_string(), group);
            }
        }
    }

    let counts_path = canonical_run_file(run_dir, &["data", "counts_clean_integer.csv"])?;
    let text = fs::read_to_string(&counts_path)
        .map_err(|e| MynxError::io(format!("无法读取 counts 文件 {}: {e}", counts_path.display())))?;
    let delimiter = detect_delimiter(&text);
    let parsed = parse_delimited(&text, delimiter);
    if parsed.len() < 2 {
        return Ok(GeneExpressionData { v: WIRE_VERSION, series: Vec::new() });
    }
    validate_record_widths(&parsed, "counts 文件 ")?;

    let headers = normalized_headers(&parsed[0]);
    validate_unique_headers(&headers)?;
    if headers.first().is_none_or(|header| header.is_empty()) {
        return Err(MynxError::validation("counts 文件缺少 gene 列"));
    }
    if headers.iter().skip(1).any(|header| header.is_empty()) {
        return Err(MynxError::validation("counts 文件包含空样本列名"));
    }
    let sample_cols: Vec<String> = headers.iter().skip(1).cloned().collect();
    if sample_cols.is_empty() {
        return Ok(GeneExpressionData { v: WIRE_VERSION, series: Vec::new() });
    }

    let target_lookup: HashMap<String, usize> = targets
        .iter()
        .enumerate()
        .map(|(idx, g)| (g.to_ascii_lowercase(), idx))
        .collect();

    let mut lib_sizes = vec![0f64; sample_cols.len()];
    let mut matched_rows: HashMap<usize, (String, Vec<f64>)> = HashMap::new();
    let mut seen_genes = std::collections::HashSet::new();
    let mut seen_target_genes = std::collections::HashSet::new();

    for (row_index, row) in parsed.iter().enumerate().skip(1) {
        if row.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        let gene = row.first().map(|s| s.trim()).unwrap_or("");
        if gene.is_empty() {
            return Err(MynxError::validation(format!(
                "counts 文件第 {} 行缺少 gene ID",
                row_index + 1
            )));
        }
        if !seen_genes.insert(gene.to_string()) {
            return Err(MynxError::validation(format!(
                "counts 文件包含重复 gene ID「{gene}」，无法计算一致的 CPM"
            )));
        }
        let mut vals = vec![0f64; sample_cols.len()];
        for (idx, cell) in row.iter().skip(1).enumerate() {
            let value = cell.trim().parse::<f64>().ok().filter(|value| value.is_finite()).ok_or_else(|| {
                MynxError::validation(format!(
                    "counts 文件第 {} 行的 gene「{gene}」、样本「{}」不是有限数值",
                    row_index + 1,
                    sample_cols[idx]
                ))
            })?;
            if value < 0.0 {
                return Err(MynxError::validation(format!(
                    "counts 文件第 {} 行的 gene「{gene}」、样本「{}」包含负计数",
                    row_index + 1,
                    sample_cols[idx]
                )));
            }
            vals[idx] = value;
            lib_sizes[idx] += value;
            if !lib_sizes[idx].is_finite() {
                return Err(MynxError::validation(format!(
                    "样本「{}」的 counts 总和超出可表示范围",
                    sample_cols[idx]
                )));
            }
        }
        if let Some(&t_idx) = target_lookup.get(&gene.to_ascii_lowercase()) {
            if !seen_target_genes.insert(t_idx) {
                return Err(MynxError::validation(format!(
                    "counts 文件包含目标 gene「{}」的重复记录，无法计算一致的 CPM",
                    targets[t_idx]
                )));
            }
            matched_rows.insert(t_idx, (gene.to_string(), vals));
        }
    }

    if let Some(index) = lib_sizes.iter().position(|size| *size <= 0.0) {
        return Err(MynxError::validation(format!(
            "样本「{}」的 counts 总和为 0，无法计算 CPM",
            sample_cols[index]
        )));
    }

    // Order samples by sample_table order if available, otherwise CSV column order.
    let col_order: Vec<usize> = if !sample_order.is_empty() {
        let mut idx_list = Vec::new();
        for s in &sample_order {
            if let Some(pos) = sample_cols.iter().position(|c| c == s) {
                idx_list.push(pos);
            }
        }
        if idx_list.is_empty() {
            (0..sample_cols.len()).collect()
        } else {
            idx_list
        }
    } else {
        (0..sample_cols.len()).collect()
    };

    let mut series = Vec::new();
    for t_idx in 0..targets.len() {
        if let Some((gene_name, vals)) = matched_rows.remove(&t_idx) {
            let samples = col_order
                .iter()
                .map(|&ci| {
                    let sname = sample_cols[ci].clone();
                    let grp = sample_group.get(&sname).cloned().unwrap_or_default();
                    let count = vals[ci];
                    let lib = lib_sizes[ci];
                    let cpm = if lib > 0.0 { count * 1_000_000.0 / lib } else { 0.0 };
                    let log2_cpm = (cpm + 1.0).log2();
                    GeneExpressionSample { sample: sname, group: grp, count, cpm, log2_cpm }
                })
                .collect();
            series.push(GeneExpressionSeries { gene: gene_name, samples });
        }
    }

    let _ = optional_number_field;
    Ok(GeneExpressionData { v: WIRE_VERSION, series })
}

// ── result files ────────────────────────────────────────────────────────────

/// `listResultImages`: png/svg/pdf files in the engine sub-directories,
/// sorted by sub-directory then file name (locale-style ordering).
pub fn list_result_files(run_dir: &str) -> Result<Vec<ResultFileItem>, MynxError> {
    let mut out = Vec::new();
    let run_root = fs::canonicalize(run_dir).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            MynxError::not_found(format!("RNA-seq 运行目录不存在: {run_dir}"))
        } else {
            MynxError::io(format!("无法访问 RNA-seq 运行目录 {run_dir}: {error}"))
        }
    })?;
    if !run_root.is_dir() {
        return Err(MynxError::validation(format!("RNA-seq 运行路径不是目录: {run_dir}")));
    }
    for subdir in RESULT_IMAGE_DIRS {
        let dir = run_root.join(subdir);
        let canonical_dir = match fs::canonicalize(&dir) {
            Ok(path) => path,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(MynxError::io(format!("无法访问结果子目录 {}: {error}", dir.display()))),
        };
        if !canonical_dir.starts_with(&run_root) {
            continue;
        }
        let entries = match fs::read_dir(&canonical_dir) {
            Ok(entries) => entries,
            Err(error) => return Err(MynxError::io(format!("无法读取结果子目录 {}: {error}", canonical_dir.display()))),
        };
        for entry in entries {
            let entry = entry.map_err(|error| MynxError::io(format!("无法读取结果文件清单: {error}")))?;
            let canonical_file = match fs::canonicalize(entry.path()) {
                Ok(path) => path,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(MynxError::io(format!("无法访问结果文件: {error}"))),
            };
            if !canonical_file.starts_with(&run_root) {
                continue;
            }
            let metadata = entry.metadata().map_err(|error| MynxError::io(format!("无法读取结果文件元数据: {error}")))?;
            if metadata.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let lower = name.to_lowercase();
            if !(lower.ends_with(".png")
                || lower.ends_with(".svg")
                || lower.ends_with(".pdf"))
            {
                continue;
            }
            out.push(ResultFileItem {
                v: WIRE_VERSION,
                subdir: (*subdir).to_string(),
                size: metadata.len(),
                mtime_ms: mtime_ms(&metadata),
                name,
            });
        }
    }
    out.sort_by(|a, b| {
        locale_cmp(&a.subdir, &b.subdir).then_with(|| locale_cmp(&a.name, &b.name))
    });
    Ok(out)
}

/// Sanitize a single filename stem (no path separators or traversal).
fn sanitize_stem(raw: &str) -> Result<String, MynxError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
    {
        return Err(MynxError::validation("非法的文件名标识"));
    }
    Ok(trimmed.to_string())
}

/// Read interactive PCA coordinates + explained variance from `plots/<job_name>_coords.csv`.
pub fn read_pca_data(run_dir: &str, job_name: &str) -> Result<PcaPlotData, MynxError> {
    let stem = sanitize_stem(job_name)?;
    let coords_path = canonical_run_file(run_dir, &["plots", &format!("{stem}_coords.csv")])?;
    let text = fs::read_to_string(&coords_path)
        .map_err(|e| MynxError::io(format!("未找到 PCA 坐标文件 {}: {e}", coords_path.display())))?;
    let delim = detect_delimiter(&text);
    let rows = parse_delimited(&text, delim);
    if rows.len() < 2 {
        return Err(MynxError::validation("PCA 坐标文件为空"));
    }
    validate_record_widths(&rows, "PCA 坐标文件 ")?;
    let header = &rows[0];
    if header.len() < 3 {
        return Err(MynxError::validation("PCA 坐标文件缺少主成分列"));
    }
    validate_unique_headers(&normalized_headers(header))?;
    let pcs: Vec<String> = header[2..].iter().map(|s| s.trim().to_string()).collect();
    if pcs.is_empty() || pcs.iter().any(String::is_empty) {
        return Err(MynxError::validation("PCA 坐标包含空的主成分名称"));
    }
    let mut points = Vec::with_capacity(rows.len() - 1);
    let mut seen_samples = std::collections::HashSet::new();
    for row in &rows[1..] {
        let sample = row.first().map(|value| value.trim()).unwrap_or("").to_string();
        let group = row.get(1).map(|value| value.trim()).unwrap_or("").to_string();
        if sample.is_empty() {
            if row.iter().any(|value| !value.trim().is_empty()) {
                return Err(MynxError::validation("PCA 坐标包含缺失的样本名"));
            }
            continue;
        }
        if !seen_samples.insert(sample.clone()) {
            return Err(MynxError::validation(format!("PCA 坐标包含重复样本: {sample}")));
        }
        let coords: Vec<f64> = (2..header.len())
            .map(|i| {
                row.get(i)
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .filter(|value| value.is_finite())
                    .ok_or_else(|| {
                        MynxError::validation(format!("PCA 样本 {sample} 的坐标缺失或无效"))
                    })
            })
            .collect::<Result<_, _>>()?;
        points.push(PcaPlotPoint { sample, group, coords });
    }
    if points.is_empty() {
        return Err(MynxError::validation("PCA 坐标没有有效样本"));
    }

    // Older runs may not include the optional variance file.
    let mut variance = vec![0.0; pcs.len()];
    let variance_path = match canonical_run_file(
        run_dir,
        &["plots", &format!("{stem}_variance.csv")],
    ) {
        Ok(path) => Some(path),
        Err(error) if error.code == ErrorCode::NotFound => None,
        Err(error) => return Err(error),
    };
    if let Some(var_path) = variance_path {
        let vtext = fs::read_to_string(&var_path)
            .map_err(|e| MynxError::io(format!("无法读取 PCA 方差文件 {}: {e}", var_path.display())))?;
        let vrows = parse_delimited(&vtext, detect_delimiter(&vtext));
        if vrows.len() < 2 {
            return Err(MynxError::validation("PCA 方差文件为空"));
        }
        validate_record_widths(&vrows, "PCA 方差文件 ")?;
        let variance_headers = normalized_headers(&vrows[0]);
        validate_unique_headers(&variance_headers)?;
        let pc_column = find_column(&variance_headers, &["PC"], "主成分")?;
        let pct_column = find_column(&variance_headers, &["percent_variance"], "方差百分比")?;
        let mut values_by_pc = HashMap::new();
        for row in vrows.iter().skip(1) {
            if row.iter().all(|cell| cell.trim().is_empty()) {
                continue;
            }
            let pc_name = row[pc_column].trim();
            let pct = row[pct_column]
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && (0.0..=100.0).contains(value))
                .ok_or_else(|| {
                    MynxError::validation("PCA 方差百分比缺失或超出 0–100%")
                })?;
            if pc_name.is_empty() || values_by_pc.insert(pc_name.to_string(), pct).is_some() {
                return Err(MynxError::validation("PCA 方差文件包含空或重复的主成分名称"));
            }
        }
        for (index, pc) in pcs.iter().enumerate() {
            variance[index] = *values_by_pc
                .get(pc)
                .ok_or_else(|| MynxError::validation(format!("PCA 方差文件缺少 {pc}")))?;
        }
    }

    Ok(PcaPlotData {
        v: WIRE_VERSION,
        name: stem,
        pcs,
        variance,
        points,
    })
}

/// Read an interactive heatmap matrix and its original correlation matrix, when available.
pub fn read_heatmap_data(
    run_dir: &str,
    stem_raw: &str,
    max_rows: Option<usize>,
) -> Result<HeatmapMatrixData, MynxError> {
    let stem = sanitize_stem(stem_raw)?;
    let path = canonical_run_file(run_dir, &["heatmap", &format!("{stem}_matrix.csv")])?;
    let text = fs::read_to_string(&path)
        .map_err(|e| MynxError::io(format!("未找到热图矩阵文件 {}: {e}", path.display())))?;
    let delim = detect_delimiter(&text);
    let parsed = parse_delimited(&text, delim);
    if parsed.len() < 2 {
        return Err(MynxError::validation("热图矩阵文件为空"));
    }
    validate_record_widths(&parsed, "热图矩阵 ")?;
    let header = &parsed[0];
    validate_unique_headers(&normalized_headers(header))?;
    let first = header.first().map(|s| s.trim().to_lowercase()).unwrap_or_default();
    let has_group_col = first == "gene_group" || first == "gene_cluster";
    let gene_idx = if has_group_col { 1 } else { 0 };
    let val_start = gene_idx + 1;
    if header.len() <= val_start {
        return Err(MynxError::validation("热图矩阵缺少样本列"));
    }
    let samples: Vec<String> = header[val_start..]
        .iter()
        .map(|s| s.trim().to_string())
        .collect();
    if samples.iter().any(String::is_empty) {
        return Err(MynxError::validation("热图矩阵包含空的样本名"));
    }
    let n_samples = samples.len();
    let cap = max_rows.unwrap_or(120).max(1);

    let mut rows: Vec<HeatmapMatrixRow> = Vec::new();
    let mut total_rows: u32 = 0;

    for r in parsed.iter().skip(1) {
        let gene = r.get(gene_idx).map(|value| value.trim()).unwrap_or("").to_string();
        if gene.is_empty() {
            continue;
        }
        let group = if has_group_col {
            let g = r[0].trim();
            if g.is_empty() { None } else { Some(g.to_string()) }
        } else {
            None
        };
        let mut values = Vec::with_capacity(n_samples);
        for si in 0..n_samples {
            let v = r
                .get(val_start + si)
                .and_then(|s| s.trim().parse::<f64>().ok())
                .filter(|x| x.is_finite())
                .ok_or_else(|| MynxError::validation(format!("热图基因 {gene} 的数值缺失或无效")))?;
            values.push(v);
        }
        total_rows += 1;
        if rows.len() < cap {
            rows.push(HeatmapMatrixRow { gene, group, values });
        }
    }
    if total_rows == 0 {
        return Err(MynxError::validation("热图矩阵没有有效基因"));
    }

    let (correlation, correlation_method) = read_correlation_matrix(run_dir, &stem, &samples)
        .map(|(matrix, method)| (Some(matrix), Some(method)))
        .unwrap_or((None, None));

    Ok(HeatmapMatrixData {
        v: WIRE_VERSION,
        stem,
        samples,
        total_rows,
        rows,
        correlation,
        correlation_method,
    })
}

fn read_correlation_matrix(
    run_dir: &str,
    stem: &str,
    samples: &[String],
) -> Option<(Vec<Vec<f64>>, String)> {
    let suffix = stem.strip_prefix("heatmap_")?;
    let path = canonical_run_file(
        run_dir,
        &["heatmap", &format!("sample_correlation_{suffix}_matrix.csv")],
    )
    .ok()?;
    let text = fs::read_to_string(path).ok()?;
    let method_path = canonical_run_file(
        run_dir,
        &["heatmap", &format!("sample_correlation_{suffix}_method.txt")],
    )
    .ok()?;
    let method = fs::read_to_string(method_path).ok()?.trim().to_lowercase();
    if !matches!(method.as_str(), "pearson" | "spearman") {
        return None;
    }
    let rows = parse_delimited(&text, detect_delimiter(&text));
    if rows.len() < samples.len() + 1 || rows[0].len() < samples.len() + 1 {
        return None;
    }
    let header = &rows[0][1..];
    let mut matrix = vec![vec![f64::NAN; samples.len()]; samples.len()];
    for (row_idx, sample) in samples.iter().enumerate() {
        let source_row = rows.iter().skip(1).find(|row| row.first().is_some_and(|name| name == sample))?;
        for (col_idx, target) in samples.iter().enumerate() {
            let source_col = header.iter().position(|name| name == target)? + 1;
            let value = source_row.get(source_col)?.trim().parse::<f64>().ok()?;
            if !value.is_finite() || !(-1.000001..=1.000001).contains(&value) {
                return None;
            }
            matrix[row_idx][col_idx] = value.clamp(-1.0, 1.0);
        }
    }
    Some((matrix, method))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use mynx_contracts::rnaseq::{FilterMethod, ShrinkMethod, TopN};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("mynx_rnaseq_{}_{nanos}", name));
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn write_run(
        base: &Path,
        name: &str,
        with_de: bool,
        with_params: bool,
    ) -> PathBuf {
        let run = base.join(name);
        fs::create_dir_all(run.join("heatmap")).expect("run dir");
        if with_de {
            fs::create_dir_all(run.join("DE")).expect("DE dir");
            fs::write(
                run.join("DE").join("DE_summary.csv"),
                "comparison,case,control\nCase_vs_Control,Case,Control\n",
            )
            .expect("DE summary");
            fs::write(
                run.join("DE").join("DE_Case_vs_Control.csv"),
                "gene,log2FC,padj\ng1,1,0.01\n",
            )
            .expect("DE table");
        }
        if with_params {
            fs::create_dir_all(run.join("prepared")).expect("prepared dir");
            fs::write(run.join("prepared").join("params.json"), "{}")
                .expect("params.json");
        }
        run
    }

    #[test]
    fn list_run_dirs_orders_newest_first() {
        let base = temp_dir("runs");
        let old = write_run(&base, "run_old", false, false);
        std::thread::sleep(Duration::from_millis(60));
        let mid = write_run(&base, "run_mid", true, false);
        std::thread::sleep(Duration::from_millis(60));
        let _new = write_run(&base, "run_new", true, true);
        // noise that must be skipped
        fs::create_dir_all(base.join("not_a_run")).expect("noise dir");
        fs::write(base.join("plain.txt"), "x").expect("noise file");

        let dirs = list_run_dirs(base.to_str().expect("utf8")).expect("run directory scan");
        assert_eq!(dirs.len(), 3, "{dirs:?}");
        assert_eq!(dirs[0].name, "run_new");
        assert_eq!(dirs[1].name, "run_mid");
        assert_eq!(dirs[2].name, "run_old");
        assert!(dirs[0].has_de && dirs[0].has_params);
        assert!(dirs[1].has_de && !dirs[1].has_params);
        assert!(!dirs[2].has_de && !dirs[2].has_params);
        assert!(dirs[0].mtime_ms >= dirs[1].mtime_ms);
        assert!(dirs[1].mtime_ms >= dirs[2].mtime_ms);
        assert!(dirs[0].path.ends_with("run_new"));

        assert!(is_run_dir(old.to_str().expect("utf8")));
        assert!(!is_run_dir(base.join("not_a_run").to_str().expect("utf8")));
        assert!(!is_run_dir(""));
        assert!(!has_de_result(old.to_str().expect("utf8")));
        assert!(has_de_result(mid.to_str().expect("utf8")));
        assert!(list_run_dirs(base.join("missing").to_str().expect("utf8"))
            .expect("missing output folder is empty")
            .is_empty());
        let file_as_base = base.join("plain.txt");
        assert!(list_run_dirs(file_as_base.to_str().expect("utf8")).is_err());

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn partial_run_directories_are_listed_without_claiming_de_results() {
        let base = temp_dir("partial");
        let run = base.join("cancelled");
        fs::create_dir_all(run.join("data")).expect("partial data dir");
        fs::create_dir_all(run.join("logs")).expect("partial logs dir");
        assert!(is_run_dir(run.to_str().expect("utf8")));
        assert!(!has_de_result(run.to_str().expect("utf8")));
        let entries = list_run_dirs(base.to_str().expect("utf8")).expect("run directory scan");
        assert_eq!(entries.len(), 1);
        assert!(!entries[0].has_de);
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn de_directory_without_readable_tables_is_not_advertised_as_complete() {
        let base = temp_dir("empty_de");
        let run = base.join("empty");
        fs::create_dir_all(run.join("DE")).expect("DE dir");
        fs::write(run.join("DE").join("DE_summary.csv"), "comparison,case,control\n")
            .expect("empty summary");
        assert!(!has_de_result(run.to_str().expect("utf8")));
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn read_pca_data_accepts_one_component() {
        let base = temp_dir("pca_one_component");
        let plots = base.join("plots");
        fs::create_dir_all(&plots).expect("plots dir");
        fs::write(
            plots.join("PCA_selected_coords.csv"),
            "sample,group,PC1\ns1,A,-1.5\ns2,B,1.5\n",
        )
        .expect("coordinates");
        fs::write(
            plots.join("PCA_selected_variance.csv"),
            "PC,percent_variance\nPC1,58.5\n",
        )
        .expect("variance");
        let data = read_pca_data(base.to_str().expect("utf8"), "PCA_selected")
            .expect("single component PCA is valid");
        assert_eq!(data.pcs, vec!["PC1"]);
        assert_eq!(data.points.len(), 2);
        assert_eq!(data.points[1].coords, vec![1.5]);
        assert_eq!(data.variance, vec![58.5]);
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn read_pca_data_rejects_invalid_variance_and_duplicate_samples() {
        let base = temp_dir("pca_invalid_variance");
        let plots = base.join("plots");
        fs::create_dir_all(&plots).expect("plots dir");
        let coords = plots.join("PCA_selected_coords.csv");
        fs::write(
            &coords,
            "sample,group,PC1\ns1,A,-1.5\ns2,B,1.5\n",
        )
        .expect("coordinates");
        let variance = plots.join("PCA_selected_variance.csv");
        fs::write(&variance, "PC,percent_variance\nPC1,101\n")
            .expect("variance");
        assert!(
            read_pca_data(base.to_str().expect("utf8"), "PCA_selected").is_err()
        );

        fs::write(&variance, "PC,percent_variance\nPC1,58.5\n")
            .expect("valid variance");
        fs::write(
            &coords,
            "sample,group,PC1\ns1,A,-1.5\ns1,A,1.5\n",
        )
        .expect("duplicate coordinates");
        assert!(
            read_pca_data(base.to_str().expect("utf8"), "PCA_selected").is_err()
        );
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn de_summary_rejects_duplicate_headers() {
        let base = temp_dir("duplicate_summary_headers");
        fs::create_dir_all(base.join("DE")).expect("DE dir");
        fs::write(
            base.join("DE").join("DE_summary.csv"),
            "comparison,case,case\nc1,A,B\n",
        )
        .expect("summary");
        assert!(read_de_summary(base.to_str().expect("utf8")).is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn de_table_rejects_duplicate_and_missing_required_columns() {
        let base = temp_dir("invalid_de_columns");
        fs::create_dir_all(base.join("DE")).expect("DE dir");
        fs::write(
            base.join("DE").join("DE_duplicate.csv"),
            "gene,log2FC,log2FC,pvalue,padj\ng1,1,2,0.01,0.02\n",
        )
        .expect("duplicate table");
        fs::write(
            base.join("DE").join("DE_missing.csv"),
            "gene,pvalue,padj\ng1,0.01,0.02\n",
        )
        .expect("missing effect table");
        assert!(read_de_table(base.to_str().expect("utf8"), "duplicate").is_err());
        assert!(read_de_table(base.to_str().expect("utf8"), "missing").is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn de_table_accepts_legacy_column_aliases() {
        let base = temp_dir("legacy_de_columns");
        fs::create_dir_all(base.join("DE")).expect("DE dir");
        fs::write(
            base.join("DE").join("DE_legacy.csv"),
            "GeneID,logFC,P.Value,adj.P.Val\ng1,1.25,0.01,0.02\n",
        )
        .expect("legacy table");
        let data = read_de_table(base.to_str().expect("utf8"), "legacy")
            .expect("legacy column aliases");
        assert_eq!(data.rows.len(), 1);
        assert_eq!(data.rows[0].gene, "g1");
        assert_eq!(data.rows[0].log2_fc, 1.25);
        assert_eq!(data.rows[0].pvalue, Some(0.01));
        assert_eq!(data.rows[0].padj, Some(0.02));
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn de_table_rejects_nonfinite_or_missing_effect_values() {
        let base = temp_dir("invalid_de_values");
        fs::create_dir_all(base.join("DE")).expect("DE dir");
        fs::write(
            base.join("DE").join("DE_bad.csv"),
            "gene,log2FC,pvalue,padj\ng1,NaN,0.01,0.02\n",
        )
        .expect("invalid table");
        assert!(read_de_table(base.to_str().expect("utf8"), "bad").is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn pca_rejects_missing_and_nonfinite_coordinates() {
        let base = temp_dir("invalid_pca_values");
        let plots = base.join("plots");
        fs::create_dir_all(&plots).expect("plots dir");
        for (name, value) in [("missing", ""), ("nan", "NaN"), ("infinity", "Inf")] {
            fs::write(
                plots.join(format!("PCA_{name}_coords.csv")),
                format!("sample,group,PC1,PC2\ns1,A,1,{value}\n"),
            )
            .expect("coordinates");
            assert!(read_pca_data(base.to_str().expect("utf8"), &format!("PCA_{name}")).is_err());
        }
        fs::write(
            plots.join("PCA_empty_coords.csv"),
            "sample,group,PC1\n,,\n",
        )
        .expect("empty coordinates");
        assert!(read_pca_data(base.to_str().expect("utf8"), "PCA_empty").is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn heatmap_rejects_missing_invalid_and_nonfinite_values() {
        let base = temp_dir("invalid_heatmap_values");
        let heatmap = base.join("heatmap");
        fs::create_dir_all(&heatmap).expect("heatmap dir");
        for (name, value) in [
            ("missing", ""),
            ("invalid", "x"),
            ("nan", "NaN"),
            ("infinity", "Inf"),
        ] {
            fs::write(
                heatmap.join(format!("heatmap_{name}_matrix.csv")),
                format!("gene,s1\ng1,{value}\n"),
            )
            .expect("matrix");
            assert!(read_heatmap_data(
                base.to_str().expect("utf8"),
                &format!("heatmap_{name}"),
                None
            )
            .is_err());
        }
        fs::write(
            heatmap.join("heatmap_empty_sample_matrix.csv"),
            "gene,,s2\ng1,1,2\n",
        )
        .expect("empty sample name");
        assert!(read_heatmap_data(
            base.to_str().expect("utf8"),
            "heatmap_empty_sample",
            None
        )
        .is_err());
        fs::write(
            heatmap.join("heatmap_empty_genes_matrix.csv"),
            "gene,s1\n,\n",
        )
        .expect("empty gene row");
        assert!(read_heatmap_data(
            base.to_str().expect("utf8"),
            "heatmap_empty_genes",
            None
        )
        .is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn result_readers_reject_rows_with_extra_fields() {
        let base = temp_dir("extra_result_fields");
        fs::create_dir_all(base.join("DE")).expect("DE dir");
        fs::create_dir_all(base.join("plots")).expect("plots dir");
        fs::create_dir_all(base.join("heatmap")).expect("heatmap dir");
        fs::write(base.join("DE/DE_summary.csv"), "comparison,case\nc1,A,B\n")
            .expect("summary");
        fs::write(
            base.join("DE/DE_c1.csv"),
            "gene,log2FC,pvalue,padj\ng1,1,0.01,0.02,extra\n",
        )
        .expect("DE table");
        fs::write(
            base.join("plots/PCA_coords.csv"),
            "sample,group,PC1\ns1,A,1,extra\n",
        )
        .expect("PCA coordinates");
        fs::write(
            base.join("heatmap/heatmap_x_matrix.csv"),
            "gene,s1\ng1,1,extra\n",
        )
        .expect("heatmap matrix");

        assert!(read_de_summary(base.to_str().expect("utf8")).is_err());
        assert!(read_de_table(base.to_str().expect("utf8"), "c1").is_err());
        assert!(read_pca_data(base.to_str().expect("utf8"), "PCA").is_err());
        assert!(read_heatmap_data(base.to_str().expect("utf8"), "heatmap_x", None).is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[cfg(unix)]
    #[test]
    fn pca_and_heatmap_reject_external_directory_symlinks() {
        use std::os::unix::fs::symlink;

        let base = temp_dir("external_result_symlinks");
        let run = base.join("run");
        let outside = base.join("outside");
        fs::create_dir_all(&run).expect("run dir");
        fs::create_dir_all(&outside.join("plots")).expect("outside plots");
        fs::create_dir_all(&outside.join("heatmap")).expect("outside heatmap");
        fs::write(outside.join("plots/PCA_coords.csv"), "sample,group,PC1\ns1,A,1\n")
            .expect("PCA coordinates");
        fs::write(outside.join("heatmap/heatmap_x_matrix.csv"), "gene,s1\ng1,1\n")
            .expect("heatmap matrix");
        symlink(outside.join("plots"), run.join("plots")).expect("plots symlink");
        symlink(outside.join("heatmap"), run.join("heatmap")).expect("heatmap symlink");

        assert!(read_pca_data(run.to_str().expect("utf8"), "PCA").is_err());
        assert!(read_heatmap_data(run.to_str().expect("utf8"), "heatmap_x", None).is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[cfg(windows)]
    #[test]
    fn pca_and_heatmap_reject_external_directory_symlinks() {
        use std::os::windows::fs::symlink_dir;

        let base = temp_dir("external_result_symlinks");
        let run = base.join("run");
        let outside = base.join("outside");
        fs::create_dir_all(&run).expect("run dir");
        fs::create_dir_all(outside.join("plots")).expect("outside plots");
        fs::create_dir_all(outside.join("heatmap")).expect("outside heatmap");
        fs::write(outside.join("plots/PCA_coords.csv"), "sample,group,PC1\ns1,A,1\n")
            .expect("PCA coordinates");
        fs::write(outside.join("heatmap/heatmap_x_matrix.csv"), "gene,s1\ng1,1\n")
            .expect("heatmap matrix");
        if symlink_dir(outside.join("plots"), run.join("plots")).is_err()
            || symlink_dir(outside.join("heatmap"), run.join("heatmap")).is_err()
        {
            fs::remove_dir_all(&base).ok();
            return;
        }

        assert!(read_pca_data(run.to_str().expect("utf8"), "PCA").is_err());
        assert!(read_heatmap_data(run.to_str().expect("utf8"), "heatmap_x", None).is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn read_heatmap_data_uses_engine_correlation_matrix_when_available() {
        let base = temp_dir("spearman_heatmap");
        let heatmap = base.join("heatmap");
        fs::create_dir_all(&heatmap).expect("heatmap dir");
        fs::write(
            heatmap.join("heatmap_overall_matrix.csv"),
            "gene,s1,s2,s3\ng1,1,1,1\ng2,2,4,3\ng3,3,9,2\n",
        )
        .expect("expression matrix");
        fs::write(
            heatmap.join("sample_correlation_overall_matrix.csv"),
            "sample,s1,s2,s3\ns1,1,0.8,-0.2\ns2,0.8,1,0.1\ns3,-0.2,0.1,1\n",
        )
        .expect("correlation matrix");
        fs::write(heatmap.join("sample_correlation_overall_method.txt"), "spearman\n")
            .expect("correlation method");
        let data = read_heatmap_data(base.to_str().expect("utf8"), "heatmap_overall", None)
            .expect("heatmap data");
        let correlation = data
            .correlation
            .as_ref()
            .expect("stored correlation matrix");
        assert!((correlation[0][1] - 0.8).abs() < 1e-12);
        assert!((correlation[0][2] + 0.2).abs() < 1e-12);
        assert_eq!(data.correlation_method.as_deref(), Some("spearman"));
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn read_heatmap_data_does_not_infer_correlation_from_scaled_matrix() {
        let base = temp_dir("heatmap_without_correlation");
        let heatmap = base.join("heatmap");
        fs::create_dir_all(&heatmap).expect("heatmap dir");
        fs::write(
            heatmap.join("heatmap_overall_matrix.csv"),
            "gene,s1,s2\ng1,-1,1\ng2,1,-1\n",
        )
        .expect("scaled expression matrix");
        let data = read_heatmap_data(base.to_str().expect("utf8"), "heatmap_overall", None)
            .expect("heatmap data");
        assert!(data.correlation.is_none());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn load_run_params_prefers_prepared_then_root() {
        let base = temp_dir("params");

        // prepared/params.json wins
        let run = base.join("with_prepared");
        fs::create_dir_all(run.join("prepared")).expect("prepared");
        fs::write(
            run.join("prepared").join("params.json"),
            r#"{"run_name":"prepared","de":{"padj":0.1,"filter":{"min_count":7}}}"#,
        )
        .expect("params");
        let config = load_run_params(run.to_str().expect("utf8")).expect("load");
        assert_eq!(config.run_name, "prepared");
        assert!((config.de.padj - 0.1).abs() < 1e-12);
        assert!((config.de.filter.min_count - 7.0).abs() < 1e-12);
        assert_eq!(config.de.filter.method, FilterMethod::FilterByExpr); // default kept
        assert_eq!(config.input.gene_col, 1); // default filled
        assert_eq!(config.steps, None); // runtime field stripped

        // legacy root params.json fallback
        let run = base.join("root_only");
        fs::create_dir_all(&run).expect("run");
        fs::write(run.join("params.json"), r#"{"run_name":"root"}"#).expect("params");
        let config = load_run_params(run.to_str().expect("utf8")).expect("load");
        assert_eq!(config.run_name, "root");

        let run = base.join("invalid_prepared_root_fallback");
        fs::create_dir_all(run.join("prepared")).expect("prepared");
        fs::write(run.join("prepared/params.json"), "{").expect("bad prepared JSON");
        fs::write(run.join("params.json"), r#"{"run_name":"root_after_error"}"#)
            .expect("legacy params");
        let config = load_run_params(run.to_str().expect("utf8")).expect("fallback load");
        assert_eq!(config.run_name, "root_after_error");

        let run = base.join("invalid_typed_params");
        fs::create_dir_all(run.join("prepared")).expect("prepared");
        fs::write(run.join("prepared/params.json"), r#"{"run_name":3}"#)
            .expect("invalid typed params");
        assert_eq!(
            load_run_params(run.to_str().expect("utf8"))
                .expect_err("invalid params must fail")
                .code,
            ErrorCode::Validation
        );

        // neither file → error
        let run = base.join("empty");
        fs::create_dir_all(&run).expect("run");
        assert_eq!(
            load_run_params(run.to_str().expect("utf8"))
                .expect_err("missing params should be distinguished")
                .code,
            ErrorCode::NotFound
        );

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn load_run_params_fills_defaults_from_partial_json() {
        let base = temp_dir("partial");
        let run = base.join("run");
        fs::create_dir_all(run.join("prepared")).expect("prepared");
        fs::write(
            run.join("prepared").join("params.json"),
            r#"{
                "comparisons": [{"name":"c1","case":"A","control":"B"}],
                "overall_heatmap": {"top_n": 42}
            }"#,
        )
        .expect("params");
        let config = load_run_params(run.to_str().expect("utf8")).expect("load");
        assert_eq!(config.comparisons.len(), 1);
        assert_eq!(config.comparisons[0].name, "c1");
        assert_eq!(config.overall_heatmap.top_n, TopN::Count(42));
        assert_eq!(config.overall_heatmap.name, "overall"); // sibling default kept
        assert_eq!(config.plots.dpi, 300); // untouched defaults elsewhere
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn top_n_accepts_only_nonnegative_integers_or_the_literal_all() {
        let all: RnaSeqConfig = serde_json::from_value(serde_json::json!({
            "overall_heatmap": { "top_n": "all" }
        }))
        .expect("literal all is valid");
        assert_eq!(
            serde_json::to_value(all.overall_heatmap.top_n).expect("serialize top_n"),
            serde_json::json!("all")
        );

        for invalid in ["All", "ALL", "oops", ""] {
            assert!(
                serde_json::from_value::<RnaSeqConfig>(serde_json::json!({
                    "overall_heatmap": { "top_n": invalid }
                }))
                .is_err(),
                "top_n={invalid:?} must be rejected"
            );
        }
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn merge_params_follows_deep_merge_semantics() {
        let mut base = RnaSeqConfig::default();
        base.output_dir = "D:/orig".to_string();
        let patch: Value = serde_json::json!({
            "de": {
                "padj": 0.01,
                "filter": {"min_count": 3.5},
                "shrink": "apeglm"
            },
            "comparisons": [{"name": "x", "case": "C", "control": "T"}],
            "input": null,
            "unknown_key": {"a": 1},
            "run_name": "renamed",
            "overall_heatmap": {"marker_genes": ["KLF4"]}
        });
        let merged = merge_params(&base, &patch);
        assert!((merged.de.padj - 0.01).abs() < 1e-12);
        assert!((merged.de.filter.min_count - 3.5).abs() < 1e-12);
        assert!((merged.de.log2fc - base.de.log2fc).abs() < 1e-12); // sibling default
        assert_eq!(merged.de.shrink, ShrinkMethod::Apeglm);
        assert_eq!(merged.comparisons.len(), 1); // arrays replace wholesale
        assert_eq!(merged.comparisons[0].name, "x");
        assert_eq!(merged.input, base.input); // null patch keeps base object
        assert_eq!(merged.run_name, "renamed"); // scalar patch replaces
        assert_eq!(merged.overall_heatmap.marker_genes, vec!["KLF4".to_string()]);
        assert_eq!(merged.output_dir, "D:/orig"); // untouched base field

        // wrong-typed patch → base returned unchanged
        let bad: Value = serde_json::json!({"input": {"gene_col": "not-a-number"}});
        assert_eq!(merge_params(&base, &bad), base);

        // non-object patch keeps the whole base
        let scalar: Value = serde_json::json!("nope");
        assert_eq!(merge_params(&base, &scalar), base);
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn merge_run_params_overrides_output_dir_and_drops_steps() {
        let mut current = RnaSeqConfig::default();
        current.output_dir = "D:/current".to_string();
        current.run_name = "current".to_string();
        let params: Value = serde_json::json!({
            "steps": ["de", "heatmap"],
            "run_name": "from_history",
            "output_dir": "D:/history"
        });
        let merged = merge_run_params(&current, &params);
        assert_eq!(merged.output_dir, "D:/current");
        assert_eq!(merged.run_name, "current"); // non-empty current wins
        assert_eq!(merged.steps, None);

        let mut current = RnaSeqConfig::default();
        current.output_dir = "D:/current2".to_string();
        current.run_name = String::new();
        let merged = merge_run_params(&current, &params);
        assert_eq!(merged.run_name, "from_history"); // empty current falls back
        assert_eq!(merged.output_dir, "D:/current2");
    }

    #[test]
    fn read_de_summary_parses_rows() {
        let base = temp_dir("de");
        let run = base.join("run");
        fs::create_dir_all(run.join("DE")).expect("DE");
        fs::write(
            run.join("DE").join("DE_summary.csv"),
            "comparison,case,control,n_case,n_control,path,method,genes_tested,padj_cutoff,log2fc_cutoff,Up,Down\n\
             c1_vs_c2,A,B,3,3,DE_c1_vs_c2.csv,deseq2,1200,0.05,1,15,23\n",
        )
        .expect("summary");
        let rows = read_de_summary(run.to_str().expect("utf8")).expect("summary");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].comparison, "c1_vs_c2");
        assert_eq!(rows[0].case, "A");
        assert_eq!(rows[0].control, "B");
        assert_eq!(rows[0].n_case, 3);
        assert_eq!(rows[0].n_control, 3);
        assert_eq!(rows[0].method, "deseq2");
        assert_eq!(rows[0].genes_tested, 1200);
        assert!((rows[0].padj_cutoff - 0.05).abs() < 1e-12);
        assert!((rows[0].log2fc_cutoff - 1.0).abs() < 1e-12);
        assert_eq!(rows[0].up, 15);
        assert_eq!(rows[0].down, 23);

        // missing file → error
        let run = base.join("no_de");
        fs::create_dir_all(&run).expect("run");
        assert!(read_de_summary(run.to_str().expect("utf8")).is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn list_result_files_collects_plot_outputs() {
        let base = temp_dir("results");
        let run = base.join("run");
        fs::create_dir_all(run.join("heatmap")).expect("heatmap");
        fs::create_dir_all(run.join("plots")).expect("plots");
        fs::create_dir_all(run.join("QC")).expect("QC");
        fs::write(run.join("heatmap").join("overall.png"), "x").expect("png");
        fs::write(run.join("heatmap").join("overall.PDF"), "x").expect("pdf");
        fs::write(run.join("heatmap").join("notes.txt"), "x").expect("txt");
        fs::write(run.join("plots").join("PCA.svg"), "x").expect("svg");
        fs::create_dir_all(run.join("plots").join("nested")).expect("nested");
        fs::write(run.join("QC").join("dist.png"), "x").expect("qc png");

        let files = list_result_files(run.to_str().expect("utf8")).expect("result file scan");
        // subdir order follows the locale-style compare: heatmap < plots < QC
        assert_eq!(files.len(), 4, "{files:?}");
        assert_eq!(files[0].subdir, "heatmap");
        assert_eq!(files[0].name, "overall.PDF");
        assert_eq!(files[1].name, "overall.png");
        assert_eq!(files[2].subdir, "plots");
        assert_eq!(files[2].name, "PCA.svg");
        assert_eq!(files[3].subdir, "QC");
        assert_eq!(files[3].name, "dist.png");
        assert_eq!(files[0].size, 1);
        assert!(files[0].v >= 1);

        fs::remove_dir_all(&base).ok();
    }

    #[cfg(unix)]
    #[test]
    fn list_result_files_rejects_external_symlinks() {
        use std::os::unix::fs::symlink;

        let base = temp_dir("result_symlinks");
        let run = base.join("run");
        let outside = base.join("outside");
        fs::create_dir_all(run.join("plots")).expect("plots");
        fs::create_dir_all(&outside).expect("outside");
        fs::write(outside.join("external.png"), "x").expect("external image");
        symlink(&outside, run.join("heatmap")).expect("external directory symlink");
        symlink(outside.join("external.png"), run.join("plots/external.png"))
            .expect("external file symlink");

        let files = list_result_files(run.to_str().expect("utf8")).expect("result file scan");
        assert!(files.is_empty(), "{files:?}");
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn read_de_table_and_gene_expression_work() {
        let base = temp_dir("de_explorer");
        let run = base.join("run");
        fs::create_dir_all(run.join("DE")).expect("DE");
        fs::create_dir_all(run.join("data")).expect("data");
        fs::write(
            run.join("DE").join("DE_summary.csv"),
            "comparison,case,control,n_case,n_control,path,method,genes_tested,padj_cutoff,log2fc_cutoff,Up,Down\n\
             KO_vs_WT,KO,WT,2,2,replicate,deseq2,2,0.01,1.5,1,0\n",
        )
        .expect("summary");
        fs::write(
            run.join("DE").join("DE_KO_vs_WT.csv"),
            "gene,ave_expr,log2FC,pvalue,padj,mean_normalized_count_WT,mean_normalized_count_KO,regulation\n\
             TP53,500.5,2.4,0.0001,0.002,200.0,801.0,Up\n\
             ACTB,1000.0,0.1,0.8,NA,990.0,1010.0,NS\n",
        )
        .expect("de csv");
        fs::write(
            run.join("data").join("sample_table.csv"),
            "sample,group\nWT1,WT\nWT2,WT\nKO1,KO\nKO2,KO\n",
        )
        .expect("sample table");
        fs::write(
            run.join("data").join("counts_clean_integer.csv"),
            "gene,WT1,WT2,KO1,KO2\nTP53,100,100,400,400\nACTB,900,900,600,600\n",
        )
        .expect("counts");

        let table = read_de_table(run.to_str().expect("utf8"), "KO_vs_WT").expect("table");
        assert_eq!(table.total_rows, 2);
        assert_eq!(table.control_label, "WT");
        assert_eq!(table.case_label, "KO");
        assert!((table.padj_cutoff - 0.01).abs() < 1e-12);
        assert_eq!(table.rows[0].gene, "TP53");
        assert_eq!(table.rows[0].regulation, "Up");
        assert_eq!(table.rows[1].padj, None);

        let expr = read_gene_expression(run.to_str().expect("utf8"), &["tp53".into()]).expect("expr");
        assert_eq!(expr.series.len(), 1);
        assert_eq!(expr.series[0].gene, "TP53");
        assert_eq!(expr.series[0].samples.len(), 4);
        assert_eq!(expr.series[0].samples[0].group, "WT");
        assert!((expr.series[0].samples[0].cpm - 100_000.0).abs() < 1e-6);
        assert!((expr.series[0].samples[2].cpm - 400_000.0).abs() < 1e-6);

        let counts_path = run.join("data").join("counts_clean_integer.csv");
        fs::write(&counts_path, "gene,WT1,WT2,KO1,KO2\nTP53,100\n").expect("short counts");
        let short_counts = read_gene_expression(run.to_str().expect("utf8"), &["TP53".into()]);
        assert!(short_counts.is_err());

        fs::write(
            &counts_path,
            "gene,WT1,WT2,KO1,KO2\nTP53,100,100,400,400\nTP53,100,100,400,400\n",
        )
        .expect("duplicate counts");
        let duplicate_counts = read_gene_expression(run.to_str().expect("utf8"), &["TP53".into()]);
        assert!(duplicate_counts.is_err());

        fs::write(
            &counts_path,
            "gene,WT1,WT2,KO1,KO2\nTP53,100,100,400,400\ntp53,100,100,400,400\n",
        )
        .expect("case-insensitive duplicate counts");
        let duplicate_target_counts =
            read_gene_expression(run.to_str().expect("utf8"), &["TP53".into()]);
        assert!(duplicate_target_counts.is_err());

        for invalid in ["not-a-number", "-1", "Inf"] {
            fs::write(
                &counts_path,
                format!("gene,WT1,WT2,KO1,KO2\nTP53,100,{invalid},400,400\n"),
            )
            .expect("invalid counts");
            let invalid_counts =
                read_gene_expression(run.to_str().expect("utf8"), &["TP53".into()]);
            assert!(invalid_counts.is_err(), "accepted {invalid}");
        }

        fs::remove_dir_all(&base).ok();
    }

    #[cfg(unix)]
    #[test]
    fn gene_expression_rejects_counts_symlink_outside_run() {
        use std::os::unix::fs::symlink;

        let base = temp_dir("gene_expr_symlink");
        let run = base.join("run");
        fs::create_dir_all(run.join("data")).expect("data dir");
        fs::write(
            base.join("outside.csv"),
            "gene,S1,S2\ng1,10,20\n",
        )
        .expect("outside counts");
        symlink(base.join("outside.csv"), run.join("data/counts_clean_integer.csv"))
            .expect("counts symlink");
        let result = read_gene_expression(run.to_str().expect("utf8"), &["g1".into()]);
        assert!(result.is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[cfg(unix)]
    #[test]
    fn de_tables_and_params_reject_symlinks_outside_run() {
        use std::os::unix::fs::symlink;

        let base = temp_dir("de_params_symlinks");
        let run = base.join("run");
        let outside = base.join("outside");
        fs::create_dir_all(outside.join("DE")).expect("outside DE");
        fs::create_dir_all(outside.join("prepared")).expect("outside prepared");
        fs::write(
            outside.join("DE/DE_summary.csv"),
            "comparison,case,control\nc1,A,B\n",
        )
        .expect("outside summary");
        fs::write(outside.join("DE/DE_c1.csv"), "gene,log2FC,pvalue,padj\ng1,1,0.1,0.2\n")
            .expect("outside DE table");
        fs::write(outside.join("prepared/params.json"), r#"{"run_name":"outside"}"#)
            .expect("outside params");
        fs::create_dir_all(&run).expect("run dir");
        symlink(outside.join("DE"), run.join("DE")).expect("DE symlink");
        symlink(outside.join("prepared"), run.join("prepared")).expect("prepared symlink");

        assert!(read_de_summary(run.to_str().expect("utf8")).is_err());
        assert!(read_de_table(run.to_str().expect("utf8"), "c1").is_err());
        assert!(load_run_params(run.to_str().expect("utf8")).is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn read_de_table_skips_untested_na_log2fc_rows_and_rejects_corrupt_tested_rows() {
        let base = temp_dir("de_table_na_lfc");
        fs::create_dir_all(base.join("DE")).expect("DE dir");
        fs::write(
            base.join("DE/DE_Case_vs_Control.csv"),
            "gene,ave_expr,log2FC,pvalue,padj,regulation\nG1,50,1.5,0.001,0.01,Up\nG_zero,0,NA,NA,NA,NA\n",
        )
        .expect("write DE");
        let tbl = read_de_table(base.to_str().expect("utf8"), "Case_vs_Control").expect("should load");
        assert_eq!(tbl.rows.len(), 1);
        assert_eq!(tbl.rows[0].gene, "G1");

        // Tested row with finite pvalue but missing log2FC must still fail validation
        fs::write(
            base.join("DE/DE_Bad.csv"),
            "gene,ave_expr,log2FC,pvalue,padj,regulation\nG_bad,50,NA,0.01,0.05,NS\n",
        )
        .expect("write bad DE");
        assert!(read_de_table(base.to_str().expect("utf8"), "Bad").is_err());
        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn read_gene_expression_ignores_blank_lines_in_sample_table_and_counts() {
        let base = temp_dir("gene_expr_blank_lines");
        fs::create_dir_all(base.join("data")).expect("data dir");
        fs::write(
            base.join("data/sample_table.csv"),
            "group,sample\nControl,S1\n\nCase,S2\n\n",
        )
        .expect("sample_table");
        fs::write(
            base.join("data/counts_clean_integer.csv"),
            "gene,S1,S2\nG1,100,200\n\n",
        )
        .expect("counts");
        let data = read_gene_expression(base.to_str().expect("utf8"), &["G1".into()]).expect("load");
        assert_eq!(data.series.len(), 1);
        assert_eq!(data.series[0].samples.len(), 2);
        fs::remove_dir_all(&base).ok();
    }
}
