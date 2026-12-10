//! Enrichr & Speedrichr enrichment analysis contracts (including multi-cluster
//! comparative enrichment and publication plot export configuration).

use crate::rnaseq::RunStatus;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use ts_rs::TS;

/// Supported Enrichr / modEnrichr organism portals.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS, JsonSchema,
)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum EnrichrPortal {
    #[default]
    Enrichr,
    FlyEnrichr,
    WormEnrichr,
    YeastEnrichr,
    FishEnrichr,
}

impl EnrichrPortal {
    pub fn base_url(self) -> &'static str {
        match self {
            EnrichrPortal::Enrichr => "https://maayanlab.cloud/Enrichr",
            EnrichrPortal::FlyEnrichr => "https://maayanlab.cloud/FlyEnrichr",
            EnrichrPortal::WormEnrichr => "https://maayanlab.cloud/WormEnrichr",
            EnrichrPortal::YeastEnrichr => "https://maayanlab.cloud/YeastEnrichr",
            EnrichrPortal::FishEnrichr => "https://maayanlab.cloud/FishEnrichr",
        }
    }

    pub fn supports_background(self) -> bool {
        matches!(self, EnrichrPortal::Enrichr)
    }

    pub fn slug(self) -> &'static str {
        match self {
            EnrichrPortal::Enrichr => "enrichr",
            EnrichrPortal::FlyEnrichr => "fly_enrichr",
            EnrichrPortal::WormEnrichr => "worm_enrichr",
            EnrichrPortal::YeastEnrichr => "yeast_enrichr",
            EnrichrPortal::FishEnrichr => "fish_enrichr",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrCategory {
    pub category_id: u32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrLibraryInfo {
    pub library_name: String,
    pub category_id: u32,
    pub num_terms: u32,
    pub gene_coverage: u32,
    pub genes_per_term: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrLibraryCatalog {
    pub v: u32,
    pub portal: EnrichrPortal,
    pub categories: Vec<EnrichrCategory>,
    pub libraries: Vec<EnrichrLibraryInfo>,
    #[ts(type = "number")]
    pub fetched_at_ms: i64,
    pub from_cache: bool,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS, JsonSchema,
)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum EnrichrClusterSourceKind {
    DeUp,
    DeDown,
    DeBoth,
    GeneCluster,
    UserListId,
    #[default]
    Custom,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase", default)]
pub struct EnrichrClusterInput {
    pub id: String,
    pub name: String,
    pub source: EnrichrClusterSourceKind,
    /// Supports crisp symbols (`TP53`) or fuzzy weighted entries (`TP53,0.85`).
    pub genes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(type = "number | null")]
    pub user_list_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase", default)]
pub struct EnrichrDeExtractRequest {
    pub v: u32,
    pub run_dir: String,
    pub comparisons: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padj_cutoff: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log2fc_cutoff: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_n: Option<u32>,
    pub include_up: bool,
    pub include_down: bool,
    pub include_combined: bool,
    pub include_background: bool,
    pub include_gene_clusters: bool,
}

impl Default for EnrichrDeExtractRequest {
    fn default() -> Self {
        Self {
            v: crate::WIRE_VERSION,
            run_dir: String::new(),
            comparisons: Vec::new(),
            padj_cutoff: None,
            log2fc_cutoff: None,
            top_n: None,
            include_up: true,
            include_down: true,
            include_combined: false,
            include_background: true,
            include_gene_clusters: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrDeExtractResult {
    pub v: u32,
    pub clusters: Vec<EnrichrClusterInput>,
    pub background_genes: Vec<String>,
    pub comparisons_found: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase", default)]
pub struct EnrichrRunRequest {
    pub v: u32,
    pub portal: EnrichrPortal,
    pub clusters: Vec<EnrichrClusterInput>,
    pub libraries: Vec<String>,
    /// Optional Speedrichr custom background gene list (supported on `Enrichr` portal).
    pub background_genes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_dir: Option<String>,
    pub padj_cutoff: f64,
    pub top_terms_per_cluster: u32,
    /// Per-library retained term limit (`0` = keep ALL terms, `> 0` = keep top N per library).
    pub max_terms_per_library: u32,
    /// Enable on-disk resume cache (`ids.json` + per-library raw JSON responses).
    pub use_cache: bool,
    /// Polite delay between live HTTP requests in milliseconds (default 150ms; raise for huge 600+ batches).
    pub request_delay_ms: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_label: Option<String>,
}

impl Default for EnrichrRunRequest {
    fn default() -> Self {
        Self {
            v: crate::WIRE_VERSION,
            portal: EnrichrPortal::Enrichr,
            clusters: Vec::new(),
            libraries: vec![
                "GO_Biological_Process_2025".into(),
                "KEGG_2021_Human".into(),
                "Reactome_Pathways_2024".into(),
            ],
            background_genes: Vec::new(),
            background_name: None,
            run_dir: None,
            padj_cutoff: 0.05,
            top_terms_per_cluster: 25,
            max_terms_per_library: 0,
            use_cache: true,
            request_delay_ms: 150,
            source_label: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrTermResult {
    pub library: String,
    pub rank: u32,
    pub term_name: String,
    pub p_value: f64,
    pub adjusted_p_value: f64,
    pub odds_ratio: f64,
    pub odds_ratio_infinite: bool,
    pub combined_score: f64,
    pub combined_score_infinite: bool,
    pub overlap_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term_size: Option<u32>,
    pub overlap_genes: Vec<String>,
    pub old_p_value: f64,
    pub old_adjusted_p_value: f64,
    pub gene_ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrClusterResult {
    pub cluster_id: String,
    pub cluster_name: String,
    pub input_gene_count: u32,
    pub submitted_genes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(type = "number | null")]
    pub user_list_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_url: Option<String>,
    pub used_background: bool,
    pub terms: Vec<EnrichrTermResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrRunResult {
    pub v: u32,
    #[ts(type = "number")]
    pub task_id: u64,
    pub status: RunStatus,
    pub portal: EnrichrPortal,
    pub libraries: Vec<String>,
    pub used_background: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_id: Option<String>,
    pub background_gene_count: u32,
    pub clusters: Vec<EnrichrClusterResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_dir: Option<String>,
    #[ts(type = "number")]
    pub created_at_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub max_terms_per_library: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_key: Option<String>,
    #[serde(default)]
    pub cache_hits: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrGenemapResult {
    pub v: u32,
    pub portal: EnrichrPortal,
    pub gene: String,
    pub libraries: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrInspectListResult {
    pub v: u32,
    pub portal: EnrichrPortal,
    #[ts(type = "number")]
    pub user_list_id: u64,
    pub description: String,
    pub genes: Vec<String>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS, JsonSchema,
)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum EnrichrPlotKind {
    #[default]
    CompareDotplot,
    Barplot,
    Dotplot,
    Heatmap,
    Network,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS, JsonSchema,
)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum EnrichrPlotMetric {
    CombinedScore,
    #[default]
    NegLog10Padj,
    NegLog10Pval,
    OddsRatio,
    GeneRatio,
    OverlapCount,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase", default)]
pub struct EnrichrPlotExportRequest {
    pub v: u32,
    pub output_dir: String,
    pub file_stem: String,
    pub plot_kind: EnrichrPlotKind,
    pub metric: EnrichrPlotMetric,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    pub palette: String,
    pub top_n: u32,
    pub width_in: f64,
    pub height_in: f64,
    pub dpi: u32,
    pub font_family: String,
    pub base_size: f64,
    pub formats: Vec<String>,
    pub clusters: Vec<EnrichrClusterResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library_filter: Option<String>,
    pub padj_cutoff: f64,
    pub max_genes_network: u32,
}

impl Default for EnrichrPlotExportRequest {
    fn default() -> Self {
        Self {
            v: crate::WIRE_VERSION,
            output_dir: String::new(),
            file_stem: "enrichr_plot".into(),
            plot_kind: EnrichrPlotKind::CompareDotplot,
            metric: EnrichrPlotMetric::NegLog10Padj,
            title: "Enrichr Functional Enrichment".into(),
            subtitle: None,
            palette: "viridis".into(),
            top_n: 10,
            width_in: 8.5,
            height_in: 6.2,
            dpi: 300,
            font_family: "Arial".into(),
            base_size: 9.0,
            formats: vec!["pdf".into(), "svg".into()],
            clusters: Vec::new(),
            library_filter: None,
            padj_cutoff: 0.05,
            max_genes_network: 40,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrPlotExportResult {
    pub v: u32,
    #[ts(type = "number")]
    pub task_id: u64,
    pub status: RunStatus,
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrMatrixFileInfo {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct EnrichrMatrixImportResult {
    pub v: u32,
    pub source_name: String,
    pub clusters: Vec<EnrichrClusterInput>,
    pub total_genes: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase", default)]
pub struct EnrichrXlsxExportRequest {
    pub v: u32,
    pub target_path: String,
    /// Per-library terms limit (`0` = keep ALL terms, `> 0` = keep top N per library).
    pub top_n: u32,
    /// When false, caps `Top Genes` preview to 20 per row (+N more) like Enrichr_Top10.
    pub include_all_overlap_genes: bool,
    pub result: EnrichrRunResult,
    /// Optional `libraryName -> categoryName` map from `datasetStatistics`.
    pub categories: HashMap<String, String>,
}

impl Default for EnrichrXlsxExportRequest {
    fn default() -> Self {
        Self {
            v: crate::WIRE_VERSION,
            target_path: String::new(),
            top_n: 10,
            include_all_overlap_genes: false,
            result: EnrichrRunResult {
                v: crate::WIRE_VERSION,
                task_id: 0,
                status: RunStatus::Idle,
                portal: EnrichrPortal::Enrichr,
                libraries: Vec::new(),
                used_background: false,
                background_id: None,
                background_gene_count: 0,
                clusters: Vec::new(),
                saved_dir: None,
                created_at_ms: 0,
                error: None,
                max_terms_per_library: 0,
                source_label: None,
                cache_key: None,
                cache_hits: 0,
            },
            categories: HashMap::new(),
        }
    }
}
