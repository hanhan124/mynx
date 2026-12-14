//! Enrichr / modEnrichr / Speedrichr service, DE/cluster extraction, and result
//! persistence (`<run_dir>/enrichment/`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mynx_contracts::enrichr::{
    EnrichrCategory, EnrichrClusterInput, EnrichrClusterResult, EnrichrClusterSourceKind,
    EnrichrDeExtractRequest, EnrichrDeExtractResult, EnrichrGenemapResult,
    EnrichrInspectListResult, EnrichrLibraryCatalog, EnrichrLibraryInfo, EnrichrMatrixFileInfo,
    EnrichrMatrixImportResult, EnrichrPortal, EnrichrRunRequest, EnrichrRunResult,
    EnrichrTermResult, EnrichrXlsxExportRequest,
};
use mynx_contracts::rnaseq::RunStatus;
use mynx_contracts::task::{LogLevel, MynxError};
use mynx_contracts::WIRE_VERSION;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::io::{join_path, path_base};
use crate::matrix::{detect_delimiter, parse_delimited};
use crate::results::read_de_summary;

const SPEEDRICHR_BASE: &str = "https://maayanlab.cloud/speedrichr/api";
const CATALOG_TTL_MS: i64 = 24 * 60 * 60 * 1000;
const REQUEST_PACING_MS: u64 = 150;
static ENRICHMENT_ARTIFACT_LOCK: Mutex<()> = Mutex::new(());
static NEXT_ATOMIC_FILE_ID: AtomicU64 = AtomicU64::new(1);

fn atomic_write(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut attempts = 0;
    let (temp_path, mut temp_file) = loop {
        let id = NEXT_ATOMIC_FILE_ID.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{file_name}.{}.{}.tmp", std::process::id(), id));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (candidate, file),
            Err(error) if error.kind() == ErrorKind::AlreadyExists && attempts < 8 => {
                attempts += 1;
            }
            Err(error) => return Err(error),
        }
    };

    let write_result = temp_file
        .write_all(contents)
        .and_then(|()| temp_file.sync_all());
    drop(temp_file);
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    Ok(())
}

pub type LogSink = Arc<dyn Fn(LogLevel, String) + Send + Sync>;
pub type ProgressSink = Arc<dyn Fn(f64) + Send + Sync>;

fn fnv1a_hex(parts: &[&str]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for part in parts {
        for b in part.as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn cluster_cache_identity(cluster: &EnrichrClusterInput) -> String {
    let genes = cluster.genes.join("\0");
    let user_list_id = if cluster.genes.is_empty() {
        cluster
            .user_list_id
            .map(|id| id.to_string())
            .unwrap_or_default()
    } else {
        String::new()
    };
    let short_id = if cluster.genes.is_empty() {
        cluster.short_id.as_deref().unwrap_or_default()
    } else {
        ""
    };
    fnv1a_hex(&[&cluster.name, &genes, &user_list_id, short_id])
}

fn resolved_cluster_cache_identity(name: &str, user_list_id: u64) -> String {
    let user_list_id = user_list_id.to_string();
    fnv1a_hex(&[name, &user_list_id])
}

fn compute_batch_cache_key(request: &EnrichrRunRequest, bg_genes: &[String]) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(request.clusters.len() + 4);
    parts.push(request.portal.slug().to_string());
    for cl in &request.clusters {
        parts.push(format!("C:{}", cluster_cache_identity(cl)));
    }
    if !bg_genes.is_empty() && request.portal.supports_background() {
        parts.push(format!("BG:{}", bg_genes.join(",")));
    }
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    fnv1a_hex(&refs)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedClusterIds {
    user_list_id: u64,
    #[serde(default)]
    short_id: Option<String>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn build_http_client() -> Result<reqwest::Client, MynxError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
        .user_agent("Mynx/3.0 (RNA-seq Enrichr Client)")
        .build()
        .map_err(|e| MynxError::internal(format!("HTTP 客户端初始化失败: {e}")))
}

/// Build an RFC-7578 `multipart/form-data` payload from key/value text fields.
fn build_multipart_form(fields: &[(&str, &str)]) -> (String, Vec<u8>) {
    let boundary = format!("----MynxEnrichrBoundary{}", now_ms());
    let mut body = Vec::with_capacity(2048);
    for (name, value) in fields {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Replace bare non-JSON `Infinity` / `-Infinity` / `+Infinity` / `NaN` tokens
/// returned by Enrichr/Speedrichr outside quoted strings with valid JSON strings
/// so `serde_json` never fails while preserving `infinite` detection.
pub fn sanitize_enrichr_json(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len() + 32);
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        let ch = bytes[i];
        if in_string {
            if let Some(c) = raw[i..].chars().next() {
                out.push(c);
                i += c.len_utf8();
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_string = false;
                }
            }
            continue;
        }

        if ch == b'"' {
            in_string = true;
            out.push('"');
            i += 1;
            continue;
        }

        let prev_is_ident = out
            .as_bytes()
            .last()
            .map(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .unwrap_or(false);

        if !prev_is_ident {
            let rest = &raw[i..];
            let matched = if rest.starts_with("Infinity") {
                Some(("Infinity", "\"Infinity\""))
            } else if rest.starts_with("-Infinity") {
                Some(("-Infinity", "\"-Infinity\""))
            } else if rest.starts_with("+Infinity") {
                Some(("+Infinity", "\"Infinity\""))
            } else if rest.starts_with("NaN") {
                Some(("NaN", "\"NaN\""))
            } else {
                None
            };
            if let Some((tok, repl)) = matched {
                let after = rest.as_bytes().get(tok.len()).copied();
                let next_ok = after
                    .map(|b| !b.is_ascii_alphanumeric() && b != b'_')
                    .unwrap_or(true);
                if next_ok {
                    out.push_str(repl);
                    i += tok.len();
                    continue;
                }
            }
        }

        if let Some(c) = raw[i..].chars().next() {
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

fn parse_enrichr_number(value: &serde_json::Value) -> (f64, bool) {
    if let Some(n) = value.as_f64() {
        if n.is_finite() {
            return (n, false);
        }
        return (0.0, n.is_infinite());
    }
    if let Some(s) = value.as_str() {
        let trimmed = s.trim();
        if trimmed.eq_ignore_ascii_case("Infinity") || trimmed.eq_ignore_ascii_case("+Infinity") {
            return (0.0, true);
        }
        if trimmed.eq_ignore_ascii_case("-Infinity") {
            return (0.0, true);
        }
        if trimmed.eq_ignore_ascii_case("NaN") {
            return (0.0, false);
        }
        if let Ok(parsed) = trimmed.parse::<f64>() {
            return (
                if parsed.is_finite() { parsed } else { 0.0 },
                parsed.is_infinite(),
            );
        }
    }
    (0.0, false)
}

#[derive(Debug, Deserialize)]
struct RawDatasetCategory {
    #[serde(rename = "categoryId")]
    category_id: u32,
    name: String,
}

#[derive(Debug, Deserialize)]
struct RawDatasetLib {
    #[serde(rename = "libraryName")]
    library_name: String,
    #[serde(rename = "categoryId")]
    category_id: u32,
    #[serde(rename = "numTerms", default)]
    num_terms: u32,
    #[serde(rename = "geneCoverage", default)]
    gene_coverage: u32,
    #[serde(rename = "genesPerTerm", default)]
    genes_per_term: f64,
    #[serde(default)]
    link: Option<String>,
    #[serde(rename = "isDefault", default)]
    is_default: bool,
}

#[derive(Debug, Deserialize)]
struct RawDatasetStatistics {
    #[serde(default)]
    categories: Vec<RawDatasetCategory>,
    #[serde(default)]
    statistics: Vec<RawDatasetLib>,
}

#[derive(Debug, Deserialize)]
struct RawAddListResponse {
    #[serde(rename = "userListId")]
    user_list_id: u64,
    #[serde(rename = "shortId", default)]
    short_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawAddBackgroundResponse {
    backgroundid: String,
}

#[derive(Debug, Deserialize)]
struct RawViewResponse {
    #[serde(default)]
    genes: Vec<String>,
    #[serde(default)]
    description: Option<String>,
}

fn catalog_cache_path(cache_dir: &Path, portal: EnrichrPortal) -> PathBuf {
    cache_dir.join(format!("enrichr_catalog_{}.json", portal.slug()))
}

/// Fetch full `/datasetStatistics` library catalog for an Enrichr portal,
/// using a 24-hour disk cache under `cache_dir` (and offline fallback if
/// network is unreachable).
pub async fn fetch_library_catalog(
    portal: EnrichrPortal,
    cache_dir: Option<&Path>,
    force_refresh: bool,
) -> Result<EnrichrLibraryCatalog, MynxError> {
    let cache_file = cache_dir.map(|d| catalog_cache_path(d, portal));
    let cached: Option<EnrichrLibraryCatalog> = cache_file
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|txt| serde_json::from_str::<EnrichrLibraryCatalog>(&txt).ok());

    if !force_refresh {
        if let Some(ref c) = cached {
            if now_ms().saturating_sub(c.fetched_at_ms) < CATALOG_TTL_MS && !c.libraries.is_empty()
            {
                let mut out = c.clone();
                out.from_cache = true;
                return Ok(out);
            }
        }
    }

    let url = format!("{}/datasetStatistics", portal.base_url());
    let client = build_http_client()?;
    let resp = match client.get(&url).send().await {
        Ok(r) => r,
        Err(err) => {
            if let Some(c) = cached {
                let mut out = c;
                out.from_cache = true;
                return Ok(out);
            }
            return Err(MynxError::io(format!("获取 Enrichr 数据库目录失败: {err}")));
        }
    };

    if !resp.status().is_success() {
        let code = resp.status();
        if let Some(c) = cached {
            let mut out = c;
            out.from_cache = true;
            return Ok(out);
        }
        return Err(MynxError::io(format!(
            "Enrichr datasetStatistics 返回状态码 {code}"
        )));
    }

    let raw_text = resp
        .text()
        .await
        .map_err(|e| MynxError::io(format!("读取数据库目录响应失败: {e}")))?;
    let clean_text = sanitize_enrichr_json(&raw_text);
    let parsed: RawDatasetStatistics = serde_json::from_str(&clean_text)
        .map_err(|e| MynxError::io(format!("解析数据库目录 JSON 失败: {e}")))?;

    let mut categories: Vec<EnrichrCategory> = parsed
        .categories
        .into_iter()
        .map(|c| EnrichrCategory {
            category_id: c.category_id,
            name: c.name,
        })
        .collect();
    categories.sort_by_key(|c| c.category_id);

    let libraries: Vec<EnrichrLibraryInfo> = parsed
        .statistics
        .into_iter()
        .map(|lib| EnrichrLibraryInfo {
            library_name: lib.library_name,
            category_id: lib.category_id,
            num_terms: lib.num_terms,
            gene_coverage: lib.gene_coverage,
            genes_per_term: if lib.genes_per_term.is_finite() {
                lib.genes_per_term
            } else {
                0.0
            },
            link: lib.link,
            is_default: lib.is_default,
        })
        .collect();

    let catalog = EnrichrLibraryCatalog {
        v: WIRE_VERSION,
        portal,
        categories,
        libraries,
        fetched_at_ms: now_ms(),
        from_cache: false,
    };

    if let Some(path) = cache_file {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&catalog) {
            let _ = atomic_write(&path, json.as_bytes());
        }
    }

    Ok(catalog)
}

/// Inspect an existing `userListId` on Enrichr (`/view?userListId=...`).
pub async fn inspect_user_list(
    portal: EnrichrPortal,
    user_list_id: u64,
) -> Result<EnrichrInspectListResult, MynxError> {
    let client = build_http_client()?;
    let url = format!("{}/view?userListId={user_list_id}", portal.base_url());
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| MynxError::io(format!("查询 Enrichr 列表失败: {e}")))?;
    if !resp.status().is_success() {
        return Err(MynxError::io(format!(
            "Enrichr /view 返回错误状态 {}",
            resp.status()
        )));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| MynxError::io(format!("读取 /view 响应失败: {e}")))?;
    let parsed: RawViewResponse = serde_json::from_str(&sanitize_enrichr_json(&text))
        .map_err(|e| MynxError::io(format!("解析 /view JSON 失败: {e}")))?;
    Ok(EnrichrInspectListResult {
        v: WIRE_VERSION,
        portal,
        user_list_id,
        description: parsed.description.unwrap_or_default(),
        genes: parsed.genes,
    })
}

/// Query `/genemap?json=true&gene=<symbol>` for reverse gene-to-term lookup.
pub async fn fetch_genemap(
    portal: EnrichrPortal,
    gene: &str,
) -> Result<EnrichrGenemapResult, MynxError> {
    let trimmed = gene.trim();
    if trimmed.is_empty() {
        return Err(MynxError::validation("基因名不能为空"));
    }
    let client = build_http_client()?;
    let url = format!(
        "{}/genemap?json=true&setup=true&gene={}",
        portal.base_url(),
        url_encode(trimmed)
    );
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| MynxError::io(format!("查询 Enrichr genemap 失败: {e}")))?;
    if !resp.status().is_success() {
        return Err(MynxError::io(format!(
            "Enrichr /genemap 返回状态码 {}",
            resp.status()
        )));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| MynxError::io(format!("读取 /genemap 响应失败: {e}")))?;
    let val: serde_json::Value = serde_json::from_str(&sanitize_enrichr_json(&text))
        .map_err(|e| MynxError::io(format!("解析 /genemap JSON 失败: {e}")))?;
    let mut libraries = HashMap::new();
    if let Some(obj) = val.get("gene").and_then(|v| v.as_object()) {
        for (lib_name, terms_val) in obj {
            if let Some(arr) = terms_val.as_array() {
                let terms: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect();
                if !terms.is_empty() {
                    libraries.insert(lib_name.clone(), terms);
                }
            }
        }
    }
    Ok(EnrichrGenemapResult {
        v: WIRE_VERSION,
        portal,
        gene: trimmed.to_string(),
        libraries,
    })
}

/// Download the official Enrichr TSV export for one `(userListId, library)`.
pub async fn fetch_official_export_tsv(
    portal: EnrichrPortal,
    user_list_id: u64,
    library: &str,
    filename_stem: &str,
) -> Result<String, MynxError> {
    let client = build_http_client()?;
    let url = format!(
        "{}/export?userListId={}&filename={}&backgroundType={}",
        portal.base_url(),
        user_list_id,
        url_encode(filename_stem),
        url_encode(library)
    );
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| MynxError::io(format!("下载 Enrichr 官方结果失败: {e}")))?;
    if !resp.status().is_success() {
        return Err(MynxError::io(format!(
            "Enrichr /export 返回状态码 {}",
            resp.status()
        )));
    }
    resp.text()
        .await
        .map_err(|e| MynxError::io(format!("读取 /export 文本失败: {e}")))
}

fn clean_gene_entries(raw_genes: &[String], preserve_weights: bool) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(raw_genes.len());
    for entry in raw_genes {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        let formatted = if preserve_weights {
            trimmed.to_string()
        } else {
            trimmed
                .split([',', '\t'])
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        };
        if formatted.is_empty() {
            continue;
        }
        let symbol_key = formatted
            .split([',', '\t'])
            .next()
            .unwrap_or("")
            .trim()
            .to_uppercase();
        if seen.insert(symbol_key) {
            out.push(formatted);
        }
    }
    out
}

/// Parse Enrichr's `[rank, term, pval, odds_ratio, combined_score, overlap_genes, adj_pval, old_pval, old_adj_pval]`
/// JSON map keyed by library name.
pub fn parse_enrichr_response_json(
    raw_json: &str,
    library_name: &str,
    input_gene_count: u32,
) -> Result<Vec<EnrichrTermResult>, MynxError> {
    let sanitized = sanitize_enrichr_json(raw_json);
    let root: serde_json::Value = serde_json::from_str(&sanitized)
        .map_err(|e| MynxError::io(format!("解析富集结果 JSON 失败 ({library_name}): {e}")))?;
    let rows = root
        .get(library_name)
        .and_then(|v| v.as_array())
        .or_else(|| {
            root.as_object()
                .and_then(|map| map.values().next())
                .and_then(|v| v.as_array())
        })
        .ok_or_else(|| MynxError::io(format!("富集响应中缺少数据库键 {library_name}")))?;

    let mut out = Vec::with_capacity(rows.len());
    for (idx, row_val) in rows.iter().enumerate() {
        let Some(cols) = row_val.as_array() else {
            continue;
        };
        if cols.len() < 7 {
            continue;
        }
        let rank = cols[0]
            .as_u64()
            .map(|n| n as u32)
            .unwrap_or((idx + 1) as u32);
        let term_name = cols[1].as_str().unwrap_or("").trim().to_string();
        if term_name.is_empty() {
            continue;
        }
        let (p_value, _) = parse_enrichr_number(&cols[2]);
        let (odds_ratio, odds_ratio_infinite) = parse_enrichr_number(&cols[3]);
        let (combined_score, combined_score_infinite) = parse_enrichr_number(&cols[4]);
        let overlap_genes: Vec<String> = cols[5]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let (adjusted_p_value, _) = parse_enrichr_number(&cols[6]);
        let (old_p_value, _) = cols
            .get(7)
            .map(parse_enrichr_number)
            .unwrap_or((0.0, false));
        let (old_adjusted_p_value, _) = cols
            .get(8)
            .map(parse_enrichr_number)
            .unwrap_or((0.0, false));
        let overlap_count = overlap_genes.len() as u32;
        let gene_ratio = if input_gene_count > 0 {
            f64::from(overlap_count) / f64::from(input_gene_count)
        } else {
            0.0
        };

        out.push(EnrichrTermResult {
            library: library_name.to_string(),
            rank,
            term_name,
            p_value,
            adjusted_p_value,
            odds_ratio,
            odds_ratio_infinite,
            combined_score,
            combined_score_infinite,
            overlap_count,
            term_size: None,
            overlap_genes,
            old_p_value,
            old_adjusted_p_value,
            gene_ratio,
        });
    }
    Ok(out)
}

async fn send_with_cancel<F, Fut>(
    token: &CancellationToken,
    op_name: &str,
    mut make_req: F,
) -> Result<reqwest::Response, MynxError>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<reqwest::Response, reqwest::Error>>,
{
    let mut attempt = 0u8;
    loop {
        if token.is_cancelled() {
            return Err(MynxError::cancelled());
        }
        let res = tokio::select! {
            _ = token.cancelled() => return Err(MynxError::cancelled()),
            out = make_req() => out,
        };
        match res {
            Ok(resp) => {
                if resp.status().as_u16() == 429 || resp.status().is_server_error() {
                    if attempt < 2 {
                        attempt += 1;
                        tokio::select! {
                            _ = token.cancelled() => return Err(MynxError::cancelled()),
                            _ = tokio::time::sleep(Duration::from_millis(450 * u64::from(attempt))) => {}
                        }
                        continue;
                    }
                    return Err(MynxError::io(format!(
                        "{op_name} 服务器返回状态码 {}",
                        resp.status()
                    )));
                }
                if !resp.status().is_success() {
                    return Err(MynxError::io(format!(
                        "{op_name} 返回错误状态码 {}",
                        resp.status()
                    )));
                }
                return Ok(resp);
            }
            Err(err) => {
                if attempt < 2 {
                    attempt += 1;
                    tokio::select! {
                        _ = token.cancelled() => return Err(MynxError::cancelled()),
                        _ = tokio::time::sleep(Duration::from_millis(400 * u64::from(attempt))) => {}
                    }
                    continue;
                }
                return Err(MynxError::io(format!("{op_name} 请求失败: {err}")));
            }
        }
    }
}

/// Execute multi-cluster Enrichr / modEnrichr / Speedrichr analysis with
/// cooperative cancellation, on-disk checkpoint/resume cache (`enrichr_batch_cache`),
/// progress fraction reporting, optional per-library Top-N or All slicing, and
/// `<run_dir>/enrichment/` persistence.
pub async fn run_enrichment(
    request: EnrichrRunRequest,
    task_id: u64,
    log: LogSink,
    token: &CancellationToken,
    cache_dir: Option<&Path>,
    progress_cb: Option<ProgressSink>,
) -> EnrichrRunResult {
    let created_at_ms = now_ms();
    let fail = |msg: String, status: RunStatus| EnrichrRunResult {
        v: WIRE_VERSION,
        task_id,
        status,
        portal: request.portal,
        libraries: request.libraries.clone(),
        used_background: false,
        background_id: None,
        background_gene_count: 0,
        clusters: Vec::new(),
        saved_dir: None,
        created_at_ms,
        error: Some(msg),
        max_terms_per_library: request.max_terms_per_library,
        source_label: request.source_label.clone(),
        cache_key: None,
        cache_hits: 0,
    };

    if request.clusters.is_empty() {
        return fail("请至少提供一个基因簇 / 基因列表".into(), RunStatus::Failed);
    }
    let libraries: Vec<String> = request
        .libraries
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if libraries.is_empty() {
        return fail("请至少选择一个 Enrichr 数据库".into(), RunStatus::Failed);
    }

    let client = match build_http_client() {
        Ok(c) => c,
        Err(e) => return fail(e.message, RunStatus::Failed),
    };

    let bg_genes = clean_gene_entries(&request.background_genes, false);
    let use_background = !bg_genes.is_empty() && request.portal.supports_background();
    if !bg_genes.is_empty() && !request.portal.supports_background() {
        log(
            LogLevel::Warning,
            "当前生物门户暂不支持 Speedrichr 自定义背景（仅 Enrichr 人类/小鼠支持），将改用标准全基因组背景。".into(),
        );
    }

    let cache_key = compute_batch_cache_key(&request, &bg_genes);
    let batch_cache_root = cache_dir.map(|d| d.join("enrichr_batch_cache").join(&cache_key));
    if request.use_cache {
        if let Some(ref dir) = batch_cache_root {
            let _ = fs::create_dir_all(dir);
        }
    }

    let mut background_id: Option<String> = None;
    if use_background {
        log(
            LogLevel::Info,
            format!(
                "正在上传自定义背景基因集（{} 个基因）到 Speedrichr…",
                bg_genes.len()
            ),
        );
        let bg_text = bg_genes.join("\n");
        let resp = match send_with_cancel(token, "Speedrichr addbackground", || {
            let (ct, body) = build_multipart_form(&[("background", &bg_text)]);
            client
                .post(format!("{SPEEDRICHR_BASE}/addbackground"))
                .header(reqwest::header::CONTENT_TYPE, ct)
                .body(body)
                .send()
        })
        .await
        {
            Ok(r) => r,
            Err(e) => {
                let status = if token.is_cancelled() {
                    RunStatus::Cancelled
                } else {
                    RunStatus::Failed
                };
                return fail(e.message, status);
            }
        };
        let raw = resp.text().await.unwrap_or_default();
        match serde_json::from_str::<RawAddBackgroundResponse>(&sanitize_enrichr_json(&raw)) {
            Ok(parsed) => {
                background_id = Some(parsed.backgroundid.clone());
                log(
                    LogLevel::Info,
                    format!(
                        "Speedrichr 背景注册成功：backgroundid = {}",
                        parsed.backgroundid
                    ),
                );
            }
            Err(e) => {
                return fail(
                    format!("解析 Speedrichr 背景响应失败: {e}"),
                    RunStatus::Failed,
                );
            }
        }
    }

    // Load or initialize cached Enrichr userListIds so resumed runs don't re-upload
    let ids_cache_path = batch_cache_root.as_ref().map(|d| d.join("ids.json"));
    let mut cached_ids: HashMap<String, CachedClusterIds> = if request.use_cache && !use_background
    {
        ids_cache_path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|txt| serde_json::from_str(&txt).ok())
            .unwrap_or_default()
    } else {
        HashMap::new()
    };

    let delay_ms = u64::from(request.request_delay_ms.max(REQUEST_PACING_MS as u32));
    let mut cluster_results = Vec::with_capacity(request.clusters.len());
    let total_steps = (request.clusters.len() * libraries.len()).max(1);
    let mut done_steps = 0usize;
    let mut cache_hits = 0u32;

    if libraries.len() * request.clusters.len() >= 20 {
        log(
            LogLevel::Info,
            format!(
                "批量任务：{} 个数据库 × {} 个簇 = {} 次查询（已开启断点续传，可随时取消或换 Top 条数重导出）",
                libraries.len(),
                request.clusters.len(),
                total_steps
            ),
        );
    }

    for cluster in &request.clusters {
        if token.is_cancelled() {
            return fail("富集分析已取消".into(), RunStatus::Cancelled);
        }

        let mut cleaned_genes = clean_gene_entries(&cluster.genes, !use_background);
        if cleaned_genes.is_empty() && cluster.user_list_id.is_none() {
            log(
                LogLevel::Warning,
                format!("簇 “{}” 无有效基因，已跳过。", cluster.name),
            );
            continue;
        }
        if use_background && cleaned_genes.is_empty() {
            if let Some(lid) = cluster.user_list_id {
                match inspect_user_list(request.portal, lid).await {
                    Ok(info) => {
                        cleaned_genes = clean_gene_entries(&info.genes, false);
                    }
                    Err(e) => {
                        log(
                            LogLevel::Warning,
                            format!("无法从 userListId={lid} 获取簇 “{}” 的基因列表，已跳过：{e}", cluster.name),
                        );
                        continue;
                    }
                }
                if cleaned_genes.is_empty() {
                    log(
                        LogLevel::Warning,
                        format!("簇 “{}”（userListId={lid}）无有效基因，已跳过。", cluster.name),
                    );
                    continue;
                }
            }
        }

        let (user_list_id, short_id, submitted_genes) =
            if !use_background && cleaned_genes.is_empty() && cluster.user_list_id.is_some() {
                let lid = cluster.user_list_id.unwrap();
                let genes = match inspect_user_list(request.portal, lid).await {
                    Ok(info) => info.genes,
                    Err(_) => Vec::new(),
                };
                (lid, cluster.short_id.clone(), genes)
            } else if request.use_cache
                && !use_background
                && cached_ids.contains_key(&cluster_cache_identity(cluster))
            {
                let hit = &cached_ids[&cluster_cache_identity(cluster)];
                log(
                    LogLevel::Info,
                    format!(
                        "复用已缓存 Enrichr 列表 [{}] -> userListId = {}",
                        cluster.name, hit.user_list_id
                    ),
                );
                (
                    hit.user_list_id,
                    hit.short_id.clone(),
                    cleaned_genes.clone(),
                )
            } else {
                let list_text = cleaned_genes.join("\n");
                let desc = cluster
                    .description
                    .clone()
                    .filter(|d| !d.trim().is_empty())
                    .unwrap_or_else(|| format!("Mynx cluster: {}", cluster.name));
                let add_url = if use_background {
                    format!("{SPEEDRICHR_BASE}/addList")
                } else {
                    format!("{}/addList", request.portal.base_url())
                };
                log(
                    LogLevel::Info,
                    format!(
                        "正在上传基因簇 [{}]（{} 个基因）…",
                        cluster.name,
                        cleaned_genes.len()
                    ),
                );
                let resp = match send_with_cancel(token, "Enrichr addList", || {
                    let (ct, body) =
                        build_multipart_form(&[("list", &list_text), ("description", &desc)]);
                    client
                        .post(&add_url)
                        .header(reqwest::header::CONTENT_TYPE, ct)
                        .body(body)
                        .send()
                })
                .await
                {
                    Ok(r) => r,
                    Err(e) => {
                        let status = if token.is_cancelled() {
                            RunStatus::Cancelled
                        } else {
                            RunStatus::Failed
                        };
                        return fail(e.message, status);
                    }
                };
                let raw = resp.text().await.unwrap_or_default();
                match serde_json::from_str::<RawAddListResponse>(&sanitize_enrichr_json(&raw)) {
                    Ok(parsed) => {
                        if request.use_cache && !use_background {
                            cached_ids.insert(
                                cluster_cache_identity(cluster),
                                CachedClusterIds {
                                    user_list_id: parsed.user_list_id,
                                    short_id: parsed.short_id.clone(),
                                },
                            );
                            if let Some(ref p) = ids_cache_path {
                                if let Ok(j) = serde_json::to_string_pretty(&cached_ids) {
                                    let _ = atomic_write(p, j.as_bytes());
                                }
                            }
                        }
                        (parsed.user_list_id, parsed.short_id, cleaned_genes.clone())
                    }
                    Err(e) => {
                        return fail(
                            format!("解析簇 [{}] addList 响应失败: {e}", cluster.name),
                            RunStatus::Failed,
                        );
                    }
                }
            };

        let input_gene_count = if !submitted_genes.is_empty() {
            submitted_genes.len() as u32
        } else {
            cluster.genes.len() as u32
        };

        let cluster_cache_dir = batch_cache_root
            .as_ref()
            .map(|d| d.join(resolved_cluster_cache_identity(&cluster.name, user_list_id)));
        if request.use_cache {
            if let Some(ref cdir) = cluster_cache_dir {
                let _ = fs::create_dir_all(cdir);
            }
        }

        let mut all_terms = Vec::new();
        for lib in &libraries {
            if token.is_cancelled() {
                return fail("富集分析已取消".into(), RunStatus::Cancelled);
            }
            done_steps += 1;
            let cache_file = cluster_cache_dir
                .as_ref()
                .map(|cdir| cdir.join(format!("{}.json", fnv1a_hex(&[lib]))));

            let mut used_cached_lib = false;
            let cached_raw: Option<String> = if request.use_cache {
                cache_file
                    .as_ref()
                    .filter(|p| fs::metadata(p).map(|m| m.len() > 2).unwrap_or(false))
                    .and_then(|p| fs::read_to_string(p).ok())
            } else {
                None
            };
            let raw_opt = cached_raw
                .as_ref()
                .filter(|raw| parse_enrichr_response_json(raw, lib, input_gene_count).is_ok())
                .cloned();
            if cached_raw.is_some() && raw_opt.is_none() {
                if let Some(path) = cache_file.as_ref() {
                    let _ = fs::remove_file(path);
                }
                log(
                    LogLevel::Warning,
                    format!("缓存的 {lib} 响应无法解析，已丢弃并重新请求。"),
                );
            }

            let raw = if let Some(cached_raw) = raw_opt {
                used_cached_lib = true;
                cache_hits += 1;
                if done_steps == 1 || done_steps == total_steps || done_steps.is_multiple_of(15) {
                    log(
                        LogLevel::Info,
                        format!(
                            "({done_steps}/{total_steps}) [缓存命中] [{}] × {lib}",
                            cluster.name
                        ),
                    );
                }
                cached_raw
            } else {
                log(
                    LogLevel::Info,
                    format!(
                        "({done_steps}/{total_steps}) 查询 [{}] × {lib}…",
                        cluster.name
                    ),
                );
                let resp = if use_background {
                    let bg_id = background_id.as_deref().unwrap_or("");
                    let form_body = format!(
                        "userListId={}&backgroundid={}&backgroundType={}",
                        user_list_id,
                        url_encode(bg_id),
                        url_encode(lib)
                    );
                    send_with_cancel(token, "Speedrichr backgroundenrich", || {
                        client
                            .post(format!("{SPEEDRICHR_BASE}/backgroundenrich"))
                            .header(
                                reqwest::header::CONTENT_TYPE,
                                "application/x-www-form-urlencoded",
                            )
                            .body(form_body.clone())
                            .send()
                    })
                    .await
                } else {
                    let url = format!(
                        "{}/enrich?userListId={}&backgroundType={}",
                        request.portal.base_url(),
                        user_list_id,
                        url_encode(lib)
                    );
                    send_with_cancel(token, "Enrichr enrich", || client.get(&url).send()).await
                };

                let resp = match resp {
                    Ok(r) => r,
                    Err(e) => {
                        let status = if token.is_cancelled() {
                            RunStatus::Cancelled
                        } else {
                            RunStatus::Failed
                        };
                        return fail(e.message, status);
                    }
                };

                let fetched = match resp.text().await {
                    Ok(t) => t,
                    Err(e) => {
                        return fail(format!("读取 {lib} 富集结果失败: {e}"), RunStatus::Failed);
                    }
                };

                if request.use_cache {
                    if let Some(ref p) = cache_file {
                        let _ = atomic_write(p, fetched.as_bytes());
                    }
                }
                fetched
            };

            match parse_enrichr_response_json(&raw, lib, input_gene_count) {
                Ok(mut parsed_terms) => {
                    if request.max_terms_per_library > 0 {
                        parsed_terms.sort_by(|a, b| {
                            a.rank.cmp(&b.rank).then_with(|| {
                                let ca = if a.combined_score_infinite {
                                    f64::INFINITY
                                } else {
                                    a.combined_score
                                };
                                let cb = if b.combined_score_infinite {
                                    f64::INFINITY
                                } else {
                                    b.combined_score
                                };
                                cb.total_cmp(&ca)
                            })
                        });
                        parsed_terms.truncate(request.max_terms_per_library as usize);
                    }
                    all_terms.append(&mut parsed_terms);
                }
                Err(e) => {
                    log(
                        LogLevel::Warning,
                        format!("[{}] {lib}: {}", cluster.name, e.message),
                    );
                }
            }

            if let Some(ref cb) = progress_cb {
                cb((done_steps as f64) / (total_steps as f64));
            }

            if !used_cached_lib && done_steps < total_steps {
                tokio::select! {
                    _ = token.cancelled() => {
                        return fail("富集分析已取消".into(), RunStatus::Cancelled);
                    }
                    _ = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
                }
            }
        }

        let share_url = if !use_background {
            short_id
                .as_ref()
                .map(|sid| format!("{}/enrich?dataset={sid}", request.portal.base_url()))
        } else {
            None
        };

        cluster_results.push(EnrichrClusterResult {
            cluster_id: cluster.id.clone(),
            cluster_name: cluster.name.clone(),
            input_gene_count,
            submitted_genes,
            user_list_id: Some(user_list_id),
            short_id,
            share_url,
            used_background: use_background,
            terms: all_terms,
        });
    }

    let mut run_result = EnrichrRunResult {
        v: WIRE_VERSION,
        task_id,
        status: RunStatus::Done,
        portal: request.portal,
        libraries,
        used_background: use_background,
        background_id,
        background_gene_count: if use_background {
            bg_genes.len() as u32
        } else {
            0
        },
        clusters: cluster_results,
        saved_dir: None,
        created_at_ms,
        error: None,
        max_terms_per_library: request.max_terms_per_library,
        source_label: request.source_label.clone(),
        cache_key: if request.use_cache {
            Some(cache_key)
        } else {
            None
        },
        cache_hits,
    };

    if let Some(ref run_dir) = request.run_dir {
        let trimmed = run_dir.trim();
        if !trimmed.is_empty() {
            match save_enrichment_artifacts(trimmed, &run_result) {
                Ok(dir) => {
                    run_result.saved_dir = Some(dir.clone());
                    log(
                        LogLevel::Success,
                        format!("富集结果与比较矩阵已保存至 {dir}"),
                    );
                }
                Err(e) => {
                    log(
                        LogLevel::Warning,
                        format!("保存富集结果到运行目录失败: {}", e.message),
                    );
                }
            }
        }
    }

    log(
        LogLevel::Success,
        format!(
            "Enrichr 富集分析完成：{} 个簇，{} 个库（缓存命中 {} 次）。",
            run_result.clusters.len(),
            run_result.libraries.len(),
            cache_hits
        ),
    );
    run_result
}

/// List `heatmap_*_matrix.csv` files generated under `<run_dir>/heatmap/`.
pub fn list_heatmap_matrix_files(run_dir: &str) -> Vec<EnrichrMatrixFileInfo> {
    let trimmed = run_dir.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let hm_dir = join_path(&[trimmed, "heatmap"]);
    let Ok(entries) = fs::read_dir(&hm_dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_lowercase().ends_with("_matrix.csv") {
            files.push(EnrichrMatrixFileInfo {
                path: join_path(&[&hm_dir, &name]),
                name,
            });
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

fn read_text_with_gbk_fallback(path: &str) -> Result<String, MynxError> {
    let bytes =
        fs::read(path).map_err(|e| MynxError::io(format!("读取矩阵文件失败 ({path}): {e}")))?;
    if let Ok(utf8) = std::str::from_utf8(&bytes) {
        return Ok(utf8.trim_start_matches('\u{feff}').to_string());
    }
    let (decoded, _, had_errors) = encoding_rs::GBK.decode(&bytes);
    if !had_errors {
        return Ok(decoded.into_owned());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Parse a heatmap cluster matrix CSV (`gene_cluster` + `gene` columns, or
/// headerless 2-column CSV) into ordered `EnrichrClusterInput` buckets.
pub fn import_heatmap_matrix_csv(path: &str) -> Result<EnrichrMatrixImportResult, MynxError> {
    let trimmed_path = path.trim().trim_matches('"');
    if trimmed_path.is_empty() {
        return Err(MynxError::validation("矩阵文件路径不能为空"));
    }
    let raw = read_text_with_gbk_fallback(trimmed_path)?;
    let delim = detect_delimiter(&raw);
    let rows = parse_delimited(&raw, delim);
    if rows.is_empty() {
        return Err(MynxError::validation("矩阵 CSV 为空"));
    }

    let first_norm: Vec<String> = rows[0]
        .iter()
        .map(|c| {
            c.trim()
                .trim_start_matches('\u{feff}')
                .trim_matches('"')
                .to_lowercase()
        })
        .collect();
    let cluster_idx_opt = first_norm
        .iter()
        .position(|h| matches!(h.as_str(), "gene_cluster" | "cluster" | "group" | "簇"));
    let gene_idx_opt = first_norm
        .iter()
        .position(|h| matches!(h.as_str(), "gene" | "symbol" | "gene_name" | "id"));

    let (has_header, ci, gi) = match (cluster_idx_opt, gene_idx_opt) {
        (Some(c), Some(g)) => (true, c, g),
        _ => (false, 0usize, 1usize),
    };

    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let mut seen: HashMap<String, HashSet<String>> = HashMap::new();

    for row in rows.iter().skip(usize::from(has_header)) {
        if row.len() <= ci.max(gi) {
            continue;
        }
        let cname = row[ci].trim().trim_matches('"').to_string();
        let gene = row[gi].trim().trim_matches('"').to_string();
        if cname.is_empty() || gene.is_empty() {
            continue;
        }
        if !map.contains_key(&cname) {
            order.push(cname.clone());
            map.insert(cname.clone(), Vec::new());
            seen.insert(cname.clone(), HashSet::new());
        }
        let key = gene.to_uppercase();
        if seen.get_mut(&cname).unwrap().insert(key) {
            map.get_mut(&cname).unwrap().push(gene);
        }
    }

    let mut total_genes = 0u32;
    let mut clusters = Vec::with_capacity(order.len());
    for cname in order {
        let genes = map.remove(&cname).unwrap_or_default();
        total_genes += genes.len() as u32;
        clusters.push(EnrichrClusterInput {
            id: format!("hm_matrix_{cname}"),
            name: cname.clone(),
            source: EnrichrClusterSourceKind::GeneCluster,
            genes,
            description: Some(format!("Heatmap matrix cluster: {cname}")),
            user_list_id: None,
            short_id: None,
        });
    }

    if clusters.is_empty() || total_genes == 0 {
        return Err(MynxError::validation(
            "未在 CSV 中识别到有效基因簇（需要 gene_cluster 与 gene 两列，或前两列分别为簇名与基因名）",
        ));
    }

    Ok(EnrichrMatrixImportResult {
        v: WIRE_VERSION,
        source_name: path_base(trimmed_path).to_string(),
        clusters,
        total_genes,
    })
}

/// If the user requests `top_n == 0` (All) or `top_n > result.max_terms_per_library`,
/// restore full per-library terms directly from `<cache_dir>/enrichr_batch_cache/<cache_key>/`
/// so changing Top N <-> All after download generates the `.xlsx` instantly.
pub fn hydrate_xlsx_request_from_cache(
    cache_dir: Option<&Path>,
    request: &mut EnrichrXlsxExportRequest,
) {
    let Some(base_cache) = cache_dir else {
        return;
    };
    let Some(ref key) = request.result.cache_key else {
        return;
    };
    if key.len() != 16 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return;
    }
    let prev_limit = request.result.max_terms_per_library;
    let needs_more = prev_limit > 0 && (request.top_n == 0 || request.top_n > prev_limit);
    if !needs_more {
        return;
    }

    let cache_root = base_cache.join("enrichr_batch_cache").join(key);
    if !cache_root.is_dir() {
        return;
    }

    let libs = request.result.libraries.clone();
    for cl in &mut request.result.clusters {
        let Some(user_list_id) = cl.user_list_id else {
            continue;
        };
        let cdir = cache_root.join(resolved_cluster_cache_identity(
            &cl.cluster_name,
            user_list_id,
        ));
        if !cdir.is_dir() {
            continue;
        }
        let mut hydrated = Vec::new();
        let mut hydrated_any = false;
        for lib in &libs {
            let file = cdir.join(format!("{}.json", fnv1a_hex(&[lib])));
            if let Ok(raw) = fs::read_to_string(&file) {
                if let Ok(mut parsed) = parse_enrichr_response_json(&raw, lib, cl.input_gene_count)
                {
                    hydrated_any = true;
                    hydrated.append(&mut parsed);
                }
            }
        }
        if hydrated_any {
            cl.terms = hydrated;
        }
    }
}

/// Extract DE Up/Down/Combined gene clusters, background tested genes, and
/// configured `gene_clusters` from an RNA-seq `run_dir`.
pub fn extract_de_clusters(
    request: EnrichrDeExtractRequest,
) -> Result<EnrichrDeExtractResult, MynxError> {
    let run_dir = request.run_dir.trim();
    if run_dir.is_empty() {
        return Err(MynxError::validation("运行目录不能为空"));
    }

    let summaries = read_de_summary(run_dir).unwrap_or_default();
    let de_dir = join_path(&[run_dir, "DE"]);

    let mut target_comparisons: Vec<(String, Option<f64>, Option<f64>)> = Vec::new();
    let filter_set: HashSet<String> = request.comparisons.iter().cloned().collect();

    if !summaries.is_empty() {
        for s in &summaries {
            if !filter_set.is_empty() && !filter_set.contains(&s.comparison) {
                continue;
            }
            target_comparisons.push((
                s.comparison.clone(),
                (s.padj_cutoff > 0.0).then_some(s.padj_cutoff),
                Some(s.log2fc_cutoff),
            ));
        }
    } else if let Ok(entries) = fs::read_dir(&de_dir) {
        let mut names = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(cmp_name) = name
                .strip_prefix("DE_")
                .and_then(|s| s.strip_suffix(".csv"))
            {
                if cmp_name != "summary" && (filter_set.is_empty() || filter_set.contains(cmp_name))
                {
                    names.push(cmp_name.to_string());
                }
            }
        }
        names.sort();
        for name in names {
            target_comparisons.push((name, None, None));
        }
    }

    let mut clusters: Vec<EnrichrClusterInput> = Vec::new();
    let mut bg_genes: Vec<String> = Vec::new();
    let mut bg_reference: Option<HashSet<String>> = None;
    let mut comparisons_found: Vec<String> = Vec::new();

    for (cmp_name, default_padj, default_lfc) in target_comparisons {
        if cmp_name.is_empty()
            || cmp_name.contains('/')
            || cmp_name.contains('\\')
            || cmp_name.contains("..")
        {
            return Err(MynxError::validation("DE_summary.csv 含有无效的比较名称"));
        }
        let csv_path = join_path(&[&de_dir, &format!("DE_{cmp_name}.csv")]);
        let Ok(raw) = fs::read_to_string(&csv_path) else {
            continue;
        };
        comparisons_found.push(cmp_name.clone());
        let delim = detect_delimiter(&raw);
        let rows = parse_delimited(&raw, delim);
        if rows.len() < 2 {
            continue;
        }
        let header: Vec<String> = rows[0]
            .iter()
            .map(|h| h.trim().trim_start_matches('\u{feff}').to_lowercase())
            .collect();
        let find_col = |names: &[&str]| -> Option<usize> {
            names
                .iter()
                .find_map(|target| header.iter().position(|h| h == target))
        };
        let Some(gene_idx) = find_col(&["gene", "symbol", "gene_name", "id"]) else {
            continue;
        };
        let padj_idx = find_col(&["padj", "fdr", "adj.p.val", "adjusted_p_value"]);
        let lfc_idx = find_col(&["log2fc", "log2foldchange", "logfc"]);
        let reg_idx = find_col(&["regulation", "status", "dir"]);
        let pvalue_idx = find_col(&["pvalue", "p.value", "p_value"]);

        let effective_padj = request.padj_cutoff.or(default_padj).unwrap_or(0.05);
        let effective_lfc = request.log2fc_cutoff.or(default_lfc).unwrap_or(1.0);
        let use_custom_cutoffs = request.padj_cutoff.is_some() || request.log2fc_cutoff.is_some();

        struct DeGene {
            gene: String,
            padj: f64,
            abs_lfc: f64,
            dir: i8, // 1 = Up, -1 = Down, 0 = NS
        }

        let mut parsed_genes: Vec<DeGene> = Vec::new();
        let mut comparison_background = Vec::new();
        let mut comparison_background_set = HashSet::new();
        for row in rows.iter().skip(1) {
            let Some(raw_gene) = row.get(gene_idx) else {
                continue;
            };
            let gene = raw_gene.trim().to_string();
            if gene.is_empty() {
                continue;
            }
            let has_testable_pvalue = pvalue_idx
                .and_then(|i| row.get(i))
                .and_then(|value| value.trim().parse::<f64>().ok())
                .is_some_and(|value| value.is_finite() && (0.0..=1.0).contains(&value));
            let background_eligible = pvalue_idx.is_none() || has_testable_pvalue;
            if request.include_background
                && background_eligible
                && comparison_background_set.insert(gene.to_uppercase())
            {
                comparison_background.push(gene.clone());
            }

            let padj = padj_idx
                .and_then(|i| row.get(i))
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or(1.0);
            let lfc = lfc_idx
                .and_then(|i| row.get(i))
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or(0.0);
            let reg = reg_idx
                .and_then(|i| row.get(i))
                .map(|v| v.trim())
                .unwrap_or("");

            let dir = if !use_custom_cutoffs
                && (reg.eq_ignore_ascii_case("Up") || reg.eq_ignore_ascii_case("Down"))
            {
                if reg.eq_ignore_ascii_case("Up") {
                    1
                } else {
                    -1
                }
            } else if !use_custom_cutoffs && reg.eq_ignore_ascii_case("NS") {
                0
            } else if padj <= effective_padj && lfc.abs() >= effective_lfc {
                if lfc >= 0.0 {
                    1
                } else {
                    -1
                }
            } else {
                0
            };

            if dir != 0 {
                parsed_genes.push(DeGene {
                    gene,
                    padj,
                    abs_lfc: lfc.abs(),
                    dir,
                });
            }
        }

        parsed_genes.sort_by(|a, b| {
            a.padj
                .total_cmp(&b.padj)
                .then_with(|| b.abs_lfc.total_cmp(&a.abs_lfc))
        });

        let cap = request.top_n.map(|n| n as usize).filter(|n| *n > 0);
        if request.include_up {
            let mut up: Vec<String> = parsed_genes
                .iter()
                .filter(|g| g.dir > 0)
                .map(|g| g.gene.clone())
                .collect();
            if let Some(max_n) = cap {
                up.truncate(max_n);
            }
            if !up.is_empty() {
                clusters.push(EnrichrClusterInput {
                    id: format!("de_up_{cmp_name}"),
                    name: format!("{cmp_name} (Up)"),
                    source: EnrichrClusterSourceKind::DeUp,
                    genes: up,
                    description: Some(format!("RNA-seq DE Up: {cmp_name}")),
                    user_list_id: None,
                    short_id: None,
                });
            }
        }
        if request.include_down {
            let mut down: Vec<String> = parsed_genes
                .iter()
                .filter(|g| g.dir < 0)
                .map(|g| g.gene.clone())
                .collect();
            if let Some(max_n) = cap {
                down.truncate(max_n);
            }
            if !down.is_empty() {
                clusters.push(EnrichrClusterInput {
                    id: format!("de_down_{cmp_name}"),
                    name: format!("{cmp_name} (Down)"),
                    source: EnrichrClusterSourceKind::DeDown,
                    genes: down,
                    description: Some(format!("RNA-seq DE Down: {cmp_name}")),
                    user_list_id: None,
                    short_id: None,
                });
            }
        }
        if request.include_combined {
            let mut both: Vec<String> = parsed_genes.iter().map(|g| g.gene.clone()).collect();
            if let Some(max_n) = cap {
                both.truncate(max_n);
            }
            if !both.is_empty() {
                clusters.push(EnrichrClusterInput {
                    id: format!("de_both_{cmp_name}"),
                    name: format!("{cmp_name} (Up+Down)"),
                    source: EnrichrClusterSourceKind::DeBoth,
                    genes: both,
                    description: Some(format!("RNA-seq DE Up+Down: {cmp_name}")),
                    user_list_id: None,
                    short_id: None,
                });
            }
        }
        if request.include_background {
            match &bg_reference {
                None => {
                    bg_genes = comparison_background;
                    bg_reference = Some(comparison_background_set);
                }
                Some(reference) if reference != &comparison_background_set => {
                    return Err(MynxError::validation(
                        "所选比较的可检验基因背景不同，Enrichr 批量分析不能共用一个背景。请一次选择一个比较，或关闭“使用实验背景”。",
                    ));
                }
                Some(_) => {}
            }
        }
    }

    if request.include_gene_clusters {
        let params_path = join_path(&[run_dir, "prepared", "params.json"]);
        let raw_params_path = if Path::new(&params_path).exists() {
            Some(params_path)
        } else {
            let legacy_path = join_path(&[run_dir, "params.json"]);
            Path::new(&legacy_path).exists().then_some(legacy_path)
        };
        if let Some(p) = raw_params_path {
            if let Ok(raw) = fs::read_to_string(p) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(gc) = val.get("gene_clusters").and_then(|v| v.as_object()) {
                        for (cluster_name, items) in gc {
                            if let Some(arr) = items.as_array() {
                                let genes: Vec<String> = arr
                                    .iter()
                                    .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                if !genes.is_empty() {
                                    clusters.push(EnrichrClusterInput {
                                        id: format!("cluster_{cluster_name}"),
                                        name: cluster_name.clone(),
                                        source: EnrichrClusterSourceKind::GeneCluster,
                                        genes,
                                        description: Some(format!("Gene cluster: {cluster_name}")),
                                        user_list_id: None,
                                        short_id: None,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(EnrichrDeExtractResult {
        v: WIRE_VERSION,
        clusters,
        background_genes: bg_genes,
        comparisons_found,
    })
}

/// Format all enrichment results into UTF-8 BOM CSV or TSV (long table).
pub fn build_long_enrichment_delimited(result: &EnrichrRunResult, sep: char) -> String {
    let mut out = String::from("\u{feff}");
    let q = |s: &str| -> String {
        if s.contains(sep) || s.contains('"') || s.contains('\n') || s.contains('\r') {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let headers = [
        "Cluster",
        "Portal",
        "Library",
        "Rank",
        "Term",
        "OverlapCount",
        "InputGeneCount",
        "GeneRatio",
        "PValue",
        "AdjustedPValue",
        "OddsRatio",
        "CombinedScore",
        "OldPValue",
        "OldAdjustedPValue",
        "OverlapGenes",
        "UserListId",
        "ShareUrl",
    ];
    out.push_str(&headers.join(&sep.to_string()));
    out.push('\n');

    for cluster in &result.clusters {
        let lid = cluster
            .user_list_id
            .map(|id| id.to_string())
            .unwrap_or_default();
        let share = cluster.share_url.as_deref().unwrap_or("");
        for term in &cluster.terms {
            let odds = if term.odds_ratio_infinite {
                "Infinity".to_string()
            } else {
                format!("{:.6}", term.odds_ratio)
            };
            let combined = if term.combined_score_infinite {
                "Infinity".to_string()
            } else {
                format!("{:.6}", term.combined_score)
            };
            let cols = [
                q(&cluster.cluster_name),
                q(result.portal.slug()),
                q(&term.library),
                term.rank.to_string(),
                q(&term.term_name),
                term.overlap_count.to_string(),
                cluster.input_gene_count.to_string(),
                format!("{:.6}", term.gene_ratio),
                format!("{:.6e}", term.p_value),
                format!("{:.6e}", term.adjusted_p_value),
                odds,
                combined,
                format!("{:.6e}", term.old_p_value),
                format!("{:.6e}", term.old_adjusted_p_value),
                q(&term.overlap_genes.join(";")),
                q(&lid),
                q(share),
            ];
            out.push_str(&cols.join(&sep.to_string()));
            out.push('\n');
        }
    }
    out
}

/// Build a multi-cluster wide comparison CSV (`Library, Term, <Cluster>_AdjPval, <Cluster>_Score, ...`).
pub fn build_cluster_comparison_csv(result: &EnrichrRunResult) -> String {
    let mut out = String::from("\u{feff}");
    let q = |s: &str| -> String {
        if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };

    let mut headers = vec![
        "Library".to_string(),
        "Term".to_string(),
        "ClustersHit".to_string(),
        "MinAdjustedPValue".to_string(),
    ];
    for c in &result.clusters {
        headers.push(q(&format!("{} | AdjP", c.cluster_name)));
        headers.push(q(&format!("{} | CombinedScore", c.cluster_name)));
        headers.push(q(&format!("{} | Overlap", c.cluster_name)));
    }
    out.push_str(&headers.join(","));
    out.push('\n');

    let mut table: BTreeMap<(String, String), Vec<Option<&EnrichrTermResult>>> = BTreeMap::new();
    let n_clusters = result.clusters.len();
    for (idx, cluster) in result.clusters.iter().enumerate() {
        for term in &cluster.terms {
            let entry = table
                .entry((term.library.clone(), term.term_name.clone()))
                .or_insert_with(|| vec![None; n_clusters]);
            if entry[idx].is_none() {
                entry[idx] = Some(term);
            }
        }
    }

    let mut rows: Vec<_> = table.into_iter().collect();
    rows.sort_by(|a, b| {
        let hits_a = a.1.iter().filter(|x| x.is_some()).count();
        let hits_b = b.1.iter().filter(|x| x.is_some()).count();
        let min_a =
            a.1.iter()
                .flatten()
                .map(|t| t.adjusted_p_value)
                .fold(f64::INFINITY, f64::min);
        let min_b =
            b.1.iter()
                .flatten()
                .map(|t| t.adjusted_p_value)
                .fold(f64::INFINITY, f64::min);
        hits_b.cmp(&hits_a).then_with(|| min_a.total_cmp(&min_b))
    });

    for ((lib, term_name), cells) in rows {
        let hits = cells.iter().filter(|x| x.is_some()).count();
        let min_p = cells
            .iter()
            .flatten()
            .map(|t| t.adjusted_p_value)
            .fold(f64::INFINITY, f64::min);
        let mut line = vec![
            q(&lib),
            q(&term_name),
            hits.to_string(),
            if min_p.is_finite() {
                format!("{min_p:.6e}")
            } else {
                String::new()
            },
        ];
        for cell in cells {
            if let Some(t) = cell {
                line.push(format!("{:.6e}", t.adjusted_p_value));
                line.push(if t.combined_score_infinite {
                    "Infinity".to_string()
                } else {
                    format!("{:.4}", t.combined_score)
                });
                line.push(format!("{}", t.overlap_count));
            } else {
                line.push(String::new());
                line.push(String::new());
                line.push(String::new());
            }
        }
        out.push_str(&line.join(","));
        out.push('\n');
    }

    out
}

pub fn save_enrichment_artifacts(
    run_dir: &str,
    result: &EnrichrRunResult,
) -> Result<String, MynxError> {
    let _guard = ENRICHMENT_ARTIFACT_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = join_path(&[run_dir, "enrichment"]);
    fs::create_dir_all(&dir).map_err(|e| MynxError::io(format!("创建富集输出目录失败: {e}")))?;

    let json = serde_json::to_string_pretty(result)
        .map_err(|e| MynxError::internal(format!("序列化富集结果失败: {e}")))?;
    let long_csv = build_long_enrichment_delimited(result, ',');
    let cmp_csv = build_cluster_comparison_csv(result);

    let runs_dir = join_path(&[&dir, "runs"]);
    fs::create_dir_all(&runs_dir)
        .map_err(|e| MynxError::io(format!("创建富集历史目录失败: {e}")))?;
    let revision = format!("{}_{}", result.created_at_ms, result.task_id);
    let snapshot = join_path(&[&runs_dir, &revision]);
    let staged = join_path(&[&runs_dir, &format!(".{revision}.tmp")]);
    if Path::new(&snapshot).exists() || Path::new(&staged).exists() {
        return Err(MynxError::io("富集归档编号冲突，拒绝覆盖既有记录"));
    }
    fs::create_dir(&staged).map_err(|e| MynxError::io(format!("创建富集归档暂存目录失败: {e}")))?;
    let stage_result = (|| -> Result<(), MynxError> {
        fs::write(join_path(&[&staged, "result.json"]), &json)
            .map_err(|e| MynxError::io(format!("写入富集归档 JSON 失败: {e}")))?;
        fs::write(join_path(&[&staged, "enrichment_long.csv"]), &long_csv)
            .map_err(|e| MynxError::io(format!("写入富集归档长表失败: {e}")))?;
        fs::write(join_path(&[&staged, "cluster_comparison.csv"]), &cmp_csv)
            .map_err(|e| MynxError::io(format!("写入富集归档比较表失败: {e}")))?;
        fs::rename(&staged, &snapshot)
            .map_err(|e| MynxError::io(format!("发布富集归档失败: {e}")))?;
        Ok(())
    })();
    if stage_result.is_err() {
        let _ = fs::remove_dir_all(&staged);
        return stage_result.map(|()| dir);
    }

    atomic_write(
        Path::new(&join_path(&[&dir, "enrichment_long.csv"])),
        long_csv.as_bytes(),
    )
    .map_err(|e| MynxError::io(format!("写入 enrichment_long.csv 失败: {e}")))?;
    atomic_write(
        Path::new(&join_path(&[&dir, "cluster_comparison.csv"])),
        cmp_csv.as_bytes(),
    )
    .map_err(|e| MynxError::io(format!("写入 cluster_comparison.csv 失败: {e}")))?;
    atomic_write(
        Path::new(&join_path(&[&dir, "latest.json"])),
        json.as_bytes(),
    )
    .map_err(|e| MynxError::io(format!("写入 latest.json 失败: {e}")))?;

    Ok(dir)
}

pub fn load_latest_enrichment(run_dir: &str) -> Result<Option<EnrichrRunResult>, MynxError> {
    let trimmed = run_dir.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let path = join_path(&[trimmed, "enrichment", "latest.json"]);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Ok(None);
    };
    let parsed: EnrichrRunResult = serde_json::from_str(&raw)
        .map_err(|e| MynxError::io(format!("读取历史富集结果失败: {e}")))?;
    Ok(Some(parsed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache_cluster(
        name: &str,
        genes: Vec<&str>,
        user_list_id: Option<u64>,
    ) -> EnrichrClusterInput {
        EnrichrClusterInput {
            id: name.to_string(),
            name: name.to_string(),
            source: if user_list_id.is_some() {
                EnrichrClusterSourceKind::UserListId
            } else {
                EnrichrClusterSourceKind::Custom
            },
            genes: genes.into_iter().map(str::to_string).collect(),
            description: None,
            user_list_id,
            short_id: None,
        }
    }

    #[test]
    fn enrichment_cache_identity_separates_remote_lists_and_sanitized_name_collisions() {
        let remote_a = cache_cluster("Imported list", vec![], Some(101));
        let remote_b = cache_cluster("Imported list", vec![], Some(202));
        let slash_name = cache_cluster("Path/Group", vec!["TP53"], None);
        let cleaned_name = cache_cluster("Path_Group", vec!["TP53"], None);
        let same_cluster = cache_cluster("Imported list", vec![], Some(101));

        assert_ne!(
            cluster_cache_identity(&remote_a),
            cluster_cache_identity(&remote_b)
        );
        assert_ne!(
            cluster_cache_identity(&slash_name),
            cluster_cache_identity(&cleaned_name)
        );
        assert_ne!(
            resolved_cluster_cache_identity("Imported list", 101),
            resolved_cluster_cache_identity("Imported list", 202),
        );
        assert_eq!(
            cluster_cache_identity(&remote_a),
            cluster_cache_identity(&same_cluster)
        );

        let make_request = |cluster| EnrichrRunRequest {
            clusters: vec![cluster],
            ..Default::default()
        };
        assert_ne!(
            compute_batch_cache_key(&make_request(remote_a), &[]),
            compute_batch_cache_key(&make_request(remote_b), &[]),
        );
    }

    #[test]
    fn atomic_write_replaces_an_existing_cache_file() {
        let dir = std::env::temp_dir().join(format!("mynx_atomic_cache_{}", now_ms()));
        fs::create_dir_all(&dir).expect("cache directory");
        let path = dir.join("entry.json");
        fs::write(&path, "old payload").expect("old cache");
        atomic_write(&path, b"complete new payload").expect("atomic replacement");
        assert_eq!(
            fs::read(&path).expect("read replacement"),
            b"complete new payload"
        );
        assert_eq!(fs::read_dir(&dir).expect("list cache").count(), 1);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sanitizes_unquoted_infinity_and_nan_only_outside_strings() {
        let raw = r#"{"KEGG_2021_Human": [[1, "Infinity pathway NaN", 0.01, Infinity, -Infinity, ["A"], 0.05, 0, NaN]]}"#;
        let clean = sanitize_enrichr_json(raw);
        let parsed = parse_enrichr_response_json(&clean, "KEGG_2021_Human", 4).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].term_name, "Infinity pathway NaN");
        assert!(parsed[0].odds_ratio_infinite);
        assert!(parsed[0].combined_score_infinite);
        assert_eq!(parsed[0].overlap_count, 1);
        assert!((parsed[0].gene_ratio - 0.25).abs() < 1e-9);
    }

    #[test]
    fn extract_de_clusters_reads_up_down_and_background_and_saves_comparison() {
        let dir = std::env::temp_dir().join(format!("mynx_enrichr_test_{}", now_ms()));
        let de_dir = dir.join("DE");
        let prep_dir = dir.join("prepared");
        fs::create_dir_all(&de_dir).unwrap();
        fs::create_dir_all(&prep_dir).unwrap();

        fs::write(
            de_dir.join("DE_summary.csv"),
            "comparison,case,control,n_case,n_control,path,method,genes_tested,padj_cutoff,log2fc_cutoff,up,down\nA_vs_B,A,B,3,3,replicate,DESeq2,4,0.05,1,2,1\n",
        )
        .unwrap();
        fs::write(
            de_dir.join("DE_A_vs_B.csv"),
            "gene,ave_expr,log2FC,pvalue,padj,regulation\nTP53,100,2.5,0.0001,0.001,Up\nMYC,80,1.8,0.001,0.005,Up\nBRCA1,60,-2.1,0.0002,0.002,Down\nGAPDH,500,0.1,0.8,0.9,NS\nUNTESTED,3,1,NA,NA,NA\n",
        )
        .unwrap();
        fs::write(
            prep_dir.join("params.json"),
            r#"{"gene_clusters":{"Markers":["TP53","GAPDH"]}}"#,
        )
        .unwrap();

        let extracted = extract_de_clusters(EnrichrDeExtractRequest {
            run_dir: dir.to_string_lossy().into_owned(),
            include_up: true,
            include_down: true,
            include_combined: false,
            include_background: true,
            include_gene_clusters: true,
            ..Default::default()
        })
        .unwrap();

        assert_eq!(extracted.background_genes.len(), 4);
        assert_eq!(extracted.clusters.len(), 3);
        assert_eq!(extracted.clusters[0].name, "A_vs_B (Up)");
        assert_eq!(extracted.clusters[0].genes, vec!["TP53", "MYC"]);
        assert_eq!(extracted.clusters[1].name, "A_vs_B (Down)");
        assert_eq!(extracted.clusters[1].genes, vec!["BRCA1"]);
        assert_eq!(extracted.clusters[2].name, "Markers");

        let run_result = EnrichrRunResult {
            v: WIRE_VERSION,
            task_id: 1,
            status: RunStatus::Done,
            portal: EnrichrPortal::Enrichr,
            libraries: vec!["KEGG_2021_Human".into()],
            used_background: true,
            background_id: Some("bg1".into()),
            background_gene_count: 4,
            clusters: vec![
                EnrichrClusterResult {
                    cluster_id: "c1".into(),
                    cluster_name: "A_vs_B (Up)".into(),
                    input_gene_count: 2,
                    submitted_genes: vec!["TP53".into(), "MYC".into()],
                    user_list_id: Some(10),
                    short_id: None,
                    share_url: None,
                    used_background: true,
                    terms: vec![EnrichrTermResult {
                        library: "KEGG_2021_Human".into(),
                        rank: 1,
                        term_name: "p53 signaling pathway".into(),
                        p_value: 1e-4,
                        adjusted_p_value: 2e-3,
                        odds_ratio: 42.0,
                        odds_ratio_infinite: false,
                        combined_score: 120.0,
                        combined_score_infinite: false,
                        overlap_count: 2,
                        term_size: None,
                        overlap_genes: vec!["TP53".into(), "MYC".into()],
                        old_p_value: 0.0,
                        old_adjusted_p_value: 0.0,
                        gene_ratio: 1.0,
                    }],
                },
                EnrichrClusterResult {
                    cluster_id: "c2".into(),
                    cluster_name: "A_vs_B (Down)".into(),
                    input_gene_count: 1,
                    submitted_genes: vec!["BRCA1".into()],
                    user_list_id: Some(11),
                    short_id: None,
                    share_url: None,
                    used_background: true,
                    terms: vec![],
                },
            ],
            saved_dir: None,
            created_at_ms: now_ms(),
            error: None,
            max_terms_per_library: 0,
            source_label: None,
            cache_key: None,
            cache_hits: 0,
        };

        let saved = save_enrichment_artifacts(&dir.to_string_lossy(), &run_result).unwrap();
        assert!(Path::new(&saved).join("cluster_comparison.csv").exists());
        let runs_dir = Path::new(&saved).join("runs");
        let first_revision = format!("{}_{}", run_result.created_at_ms, run_result.task_id);
        assert!(runs_dir.join(&first_revision).join("result.json").exists());

        let mut second_run = run_result.clone();
        second_run.task_id += 1;
        second_run.created_at_ms += 1;
        save_enrichment_artifacts(&dir.to_string_lossy(), &second_run).unwrap();
        assert_eq!(fs::read_dir(&runs_dir).unwrap().count(), 2);

        let restored = load_latest_enrichment(&dir.to_string_lossy())
            .unwrap()
            .unwrap();
        assert_eq!(restored.clusters.len(), 2);
        assert_eq!(restored.task_id, second_run.task_id);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_artifact_saves_keep_each_revision_and_publish_a_valid_latest() {
        let dir = std::env::temp_dir().join(format!("mynx_enrichr_concurrent_{}", now_ms()));
        fs::create_dir_all(&dir).expect("run dir");
        let make_result = |task_id| EnrichrRunResult {
            v: WIRE_VERSION,
            task_id,
            status: RunStatus::Done,
            portal: EnrichrPortal::Enrichr,
            libraries: vec!["KEGG".into()],
            used_background: false,
            background_id: None,
            background_gene_count: 0,
            clusters: vec![],
            saved_dir: None,
            created_at_ms: now_ms() + task_id as i64,
            error: None,
            max_terms_per_library: 0,
            source_label: None,
            cache_key: None,
            cache_hits: 0,
        };
        let results = [
            make_result(501),
            make_result(502),
            make_result(503),
            make_result(504),
        ];
        std::thread::scope(|scope| {
            for result in results.iter().cloned() {
                let run_dir = dir.clone();
                scope.spawn(move || save_enrichment_artifacts(&run_dir.to_string_lossy(), &result));
            }
        });
        let runs_dir = dir.join("enrichment").join("runs");
        assert_eq!(
            fs::read_dir(&runs_dir).expect("runs dir").count(),
            results.len()
        );
        let latest = load_latest_enrichment(&dir.to_string_lossy())
            .expect("valid latest")
            .expect("latest exists");
        assert!(results
            .iter()
            .any(|result| result.task_id == latest.task_id));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn batch_extraction_rejects_comparisons_with_different_tested_backgrounds() {
        let dir = std::env::temp_dir().join(format!("mynx_enrichr_bg_{}", now_ms()));
        let de_dir = dir.join("DE");
        fs::create_dir_all(&de_dir).unwrap();
        fs::write(
            de_dir.join("DE_summary.csv"),
            "comparison,case,control,path,method,padj_cutoff,log2fc_cutoff\nA_vs_B,A,B,replicate,DESeq2,0.05,1\nC_vs_B,C,B,replicate,DESeq2,0.05,1\n",
        )
        .unwrap();
        fs::write(
            de_dir.join("DE_A_vs_B.csv"),
            "gene,log2FC,padj,regulation\ng1,1,0.01,Up\ng2,0,1,NS\n",
        )
        .unwrap();
        fs::write(
            de_dir.join("DE_C_vs_B.csv"),
            "gene,log2FC,padj,regulation\ng1,1,0.01,Up\ng3,0,1,NS\n",
        )
        .unwrap();

        let error = extract_de_clusters(EnrichrDeExtractRequest {
            run_dir: dir.to_string_lossy().into_owned(),
            comparisons: vec!["A_vs_B".into(), "C_vs_B".into()],
            include_up: true,
            include_background: true,
            ..Default::default()
        })
        .expect_err("backgrounds must not be merged across comparisons");
        assert!(error.message.contains("背景不同"), "{}", error.message);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn imports_heatmap_matrix_csv_preserving_clusters() {
        let dir = std::env::temp_dir().join(format!("mynx_matrix_test_{}", now_ms()));
        let hm_dir = dir.join("heatmap");
        fs::create_dir_all(&hm_dir).unwrap();
        let matrix_path = hm_dir.join("heatmap_overall_matrix.csv");
        fs::write(
            &matrix_path,
            "gene_cluster,gene,S1,S2\n\"C1\",\"TP53\",1.2,-0.5\n\"C1\",\"MYC\",0.9,-0.2\n\"C2\",\"TYR\",-1.1,2.0\n",
        )
        .unwrap();

        let listed = list_heatmap_matrix_files(&dir.to_string_lossy());
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "heatmap_overall_matrix.csv");

        let parsed = import_heatmap_matrix_csv(&matrix_path.to_string_lossy()).unwrap();
        assert_eq!(parsed.clusters.len(), 2);
        assert_eq!(parsed.clusters[0].name, "C1");
        assert_eq!(parsed.clusters[0].genes, vec!["TP53", "MYC"]);
        assert_eq!(parsed.clusters[1].name, "C2");
        assert_eq!(parsed.total_genes, 3);

        let _ = fs::remove_dir_all(&dir);
    }
}
