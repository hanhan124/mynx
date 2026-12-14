//! RNA-seq contracts. `RnaSeqConfig` is the params.json contract consumed by
//! `r/rnaseq_engine.R`; field names and defaults must stay in lockstep with
//! the reference engine. Legacy params.json files (written by the previous
//! frontend) deserialize via serde defaults.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

// ── Config tree (params.json) ───────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum MatrixFormat {
    CountsMatrix,
    Featurecounts,
    Htseq,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum DeMethod {
    Deseq2,
    Edger,
    LimmaVoom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum ShrinkMethod {
    None,
    Apeglm,
    Ashr,
    Normal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum FilterMethod {
    #[serde(rename = "filterByExpr")]
    FilterByExpr,
    MinCpm,
    MinCount,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum DuplicateGenes {
    Sum,
    MaxMean,
    MakeUnique,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum CountRounding {
    Round,
    Floor,
    Ceiling,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum HeatmapTransform {
    Vst,
    Rlog,
    Logcpm,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum HeatmapScale {
    Row,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum LegendPos {
    Right,
    Bottom,
    Top,
    Left,
    #[serde(rename = "none")]
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum VolcanoLabelMode {
    Auto,
    Both,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum GeneSource {
    Variable,
    Deg,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum ComparisonMode {
    Auto,
    Replicate,
    Noreplicate,
}

/// `top_n` accepts a number or the literal "all".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(untagged)]
pub enum TopN {
    Count(u32),
    All(TopNAll),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum TopNAll {
    All,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct InputOptions {
    pub count_file: String,
    pub gene_col: u32,
    pub drop_empty_gene: bool,
    pub duplicate_genes: DuplicateGenes,
    pub rounding: CountRounding,
    pub species: String,
    pub convert_gene_ids: bool,
    pub target_id_type: String,
}

impl Default for InputOptions {
    fn default() -> Self {
        Self {
            count_file: String::new(),
            gene_col: 1,
            drop_empty_gene: true,
            duplicate_genes: DuplicateGenes::Sum,
            rounding: CountRounding::Round,
            species: "none".into(),
            convert_gene_ids: false,
            target_id_type: "symbol".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct DeFilter {
    pub method: FilterMethod,
    pub min_count: f64,
    pub min_total_count: f64,
    pub min_cpm: f64,
    pub min_samples: u32,
}

impl Default for DeFilter {
    fn default() -> Self {
        Self {
            method: FilterMethod::FilterByExpr,
            min_count: 10.0,
            min_total_count: 15.0,
            min_cpm: 0.5,
            min_samples: 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct DeOptions {
    pub method: DeMethod,
    pub modeling_scope: String,
    pub padj: f64,
    pub log2fc: f64,
    pub bcv: f64,
    pub shrink: ShrinkMethod,
    pub use_batch: bool,
    pub p_adjust_method: String,
    pub fit_type: String,
    pub independent_filtering: bool,
    pub cooks_cutoff: bool,
    pub norm_method: String,
    pub lfc_threshold_test: bool,
    pub filter: DeFilter,
}

impl Default for DeOptions {
    fn default() -> Self {
        Self {
            method: DeMethod::Deseq2,
            modeling_scope: "global".into(),
            padj: 0.05,
            log2fc: 1.0,
            bcv: 0.4,
            shrink: ShrinkMethod::None,
            use_batch: true,
            p_adjust_method: "BH".into(),
            fit_type: "parametric".into(),
            independent_filtering: true,
            cooks_cutoff: true,
            norm_method: "TMM".into(),
            lfc_threshold_test: false,
            filter: DeFilter::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
#[derive(Default)]
pub struct Comparison {
    pub name: String,
    pub case: String,
    pub control: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<ComparisonMode>,
}


#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct HeatmapStyle {
    pub transform: HeatmapTransform,
    pub scale: HeatmapScale,
    pub palette: String,
    pub reverse_palette: bool,
    pub zlim: f64,
    pub group_palette: String,
    pub gene_group_palette: String,
    pub cluster_rows: bool,
    pub cluster_columns: bool,
    pub show_row_dend: bool,
    pub show_column_dend: bool,
    pub border: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_border_color: Option<String>,
    pub show_cell_values: bool,
    pub column_split_by_group: bool,
    pub row_gap_mm: f64,
    pub column_gap_mm: f64,
    pub legend_pos: LegendPos,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legend_title: Option<String>,
    pub row_distance: String,
    pub column_distance: String,
    pub cluster_method: String,
    pub column_names_rot: f64,
    pub column_names_side: Side,
    pub row_names_side: Side,
    pub group_bar_height: f64,
    pub cluster_bar_width: f64,
    pub cluster_bar_side: Side,
    pub row_title_rot: f64,
    /// `null` lets the engine decide based on row count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_row_names: Option<bool>,
    pub show_row_title: bool,
    pub cluster_label_on_bar: bool,
    pub row_names_italic: bool,
    pub row_names_bold: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_names_size: Option<f64>,
    pub show_column_names: bool,
    pub column_names_bold: bool,
    pub column_names_italic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_names_size: Option<f64>,
    pub show_annotation_name: bool,
    pub group_legend_title: Option<String>,
    pub show_title: bool,
    pub show_batch: bool,
    pub font_size: f64,
    pub marker_font_size: f64,
    pub max_cluster_rows: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_raster: Option<bool>,
    pub raster_quality: u32,
    pub formats: Vec<String>,
    pub dpi: u32,
}

impl Default for HeatmapStyle {
    fn default() -> Self {
        Self {
            transform: HeatmapTransform::Vst,
            scale: HeatmapScale::Row,
            palette: "RdBu".into(),
            reverse_palette: true,
            zlim: 2.0,
            group_palette: "Set2".into(),
            gene_group_palette: "Dark2".into(),
            cluster_rows: true,
            cluster_columns: false,
            show_row_dend: false,
            show_column_dend: false,
            border: false,
            cell_border_color: None,
            show_cell_values: false,
            column_split_by_group: false,
            row_gap_mm: 1.0,
            column_gap_mm: 1.0,
            legend_pos: LegendPos::Right,
            legend_title: None,
            row_distance: "pearson".into(),
            column_distance: "euclidean".into(),
            cluster_method: "ward.D2".into(),
            column_names_rot: 0.0,
            column_names_side: Side::Top,
            row_names_side: Side::Right,
            group_bar_height: 1.0,
            cluster_bar_width: 5.0,
            cluster_bar_side: Side::Left,
            row_title_rot: 0.0,
            show_row_names: None,
            show_row_title: true,
            cluster_label_on_bar: true,
            row_names_italic: true,
            row_names_bold: false,
            row_names_size: None,
            show_column_names: true,
            column_names_bold: false,
            column_names_italic: false,
            column_names_size: None,
            show_annotation_name: false,
            group_legend_title: Some(String::new()),
            show_title: false,
            show_batch: true,
            font_size: 9.0,
            marker_font_size: 8.0,
            max_cluster_rows: 5000,
            width: None,
            height: None,
            row_mm: None,
            use_raster: None,
            raster_quality: 1,
            formats: vec!["png".into()],
            dpi: 600,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct OverallHeatmap {
    pub enabled: bool,
    pub name: String,
    pub gene_source: GeneSource,
    pub top_n: TopN,
    pub expressed_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparisons: Option<Vec<String>>,
    pub max_genes: u32,
    pub marker_genes: Vec<String>,
    pub marker_add_missing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub samples: Option<Vec<String>>,
    pub n_clusters: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legend_pos: Option<LegendPos>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster_bar_side: Option<Side>,
    pub sample_correlation: bool,
    pub correlation_method: String,
    pub correlation_palette: String,
    pub correlation_show_numbers: bool,
    pub correlation_show_annotation_name: bool,
}

impl Default for OverallHeatmap {
    fn default() -> Self {
        Self {
            enabled: true,
            name: "overall".into(),
            gene_source: GeneSource::Variable,
            top_n: TopN::All(TopNAll::All),
            expressed_only: true,
            comparisons: None,
            max_genes: 2000,
            marker_genes: Vec::new(),
            marker_add_missing: true,
            samples: None,
            n_clusters: Some(3),
            legend_pos: None,
            cluster_bar_side: None,
            sample_correlation: true,
            correlation_method: "pearson".into(),
            correlation_palette: "YlOrRd".into(),
            correlation_show_numbers: false,
            correlation_show_annotation_name: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
#[derive(Default)]
pub struct SelectedHeatmapOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cluster_rows: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster_columns: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_row_dend: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_column_dend: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_border_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_cell_values: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_row_title: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legend_pos: Option<LegendPos>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster_bar_side: Option<Side>,
}


#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
#[derive(Default)]
pub struct SelectedHeatmapJob {
    pub name: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub samples: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(type = "Record<string, string[]> | null")]
    #[schemars(schema_with = "crate::json_any_schema")]
    pub gene_groups: Option<serde_json::Map<String, serde_json::Value>>,
    pub n_clusters: Option<u32>,
    #[serde(default)]
    pub options: SelectedHeatmapOptions,
}


#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct PcaJob {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub samples: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<String>,
    pub ntop: u32,
    pub pcs: [u32; 2],
    pub scale_pca: bool,
    pub point_size: f64,
    pub point_alpha: f64,
    pub shape_by: String,
    pub label_samples: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_size: Option<f64>,
    pub ellipse: bool,
    pub ellipse_level: f64,
    pub ellipse_fill: bool,
    pub show_zero_lines: bool,
    pub legend_pos: LegendPos,
    pub square_panel: bool,
    pub width_mm: f64,
    pub height_mm: f64,
}

impl Default for PcaJob {
    fn default() -> Self {
        Self {
            name: "PCA_selected".into(),
            title: None,
            enabled: None,
            samples: None,
            palette: None,
            ntop: 500,
            pcs: [1, 2],
            scale_pca: false,
            point_size: 2.2,
            point_alpha: 0.95,
            shape_by: "none".into(),
            label_samples: true,
            label_size: None,
            ellipse: false,
            ellipse_level: 0.95,
            ellipse_fill: false,
            show_zero_lines: true,
            legend_pos: LegendPos::Right,
            square_panel: true,
            width_mm: 76.0,
            height_mm: 62.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct VolcanoOptions {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparisons: Option<Vec<String>>,
    pub label_top: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_genes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_mode: Option<VolcanoLabelMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_size: Option<f64>,
    pub label_italic: bool,
    pub label_boxed: bool,
    pub highlight_custom_genes: bool,
    pub y_metric: String,
    pub point_size: f64,
    pub point_alpha: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub down_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ns_color: Option<String>,
    pub show_threshold_lines: bool,
    pub square_panel: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xlim: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ylim: Option<f64>,
    pub width_mm: f64,
    pub height_mm: f64,
    pub legend_pos: LegendPos,
    pub show_subtitle: bool,
}

impl Default for VolcanoOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            comparisons: None,
            label_top: 10,
            label_genes: None,
            label_mode: None,
            label_size: None,
            label_italic: true,
            label_boxed: false,
            highlight_custom_genes: false,
            y_metric: "padj".into(),
            point_size: 0.5,
            point_alpha: 0.7,
            up_color: None,
            down_color: None,
            ns_color: None,
            show_threshold_lines: true,
            square_panel: true,
            xlim: None,
            ylim: None,
            width_mm: 78.0,
            height_mm: 70.0,
            legend_pos: LegendPos::Right,
            show_subtitle: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct AdditionalPlotsOptions {
    pub enabled: bool,
    pub ma: bool,
    pub sample_distance: bool,
    pub mds: bool,
    pub library_size: bool,
    pub expression_distribution: bool,
    pub deg_summary: bool,
    pub deg_dotplot: bool,
    pub gene_expression: bool,
    pub gene_expr_style: String,
    pub upset: bool,
    pub deg_matrix: bool,
    pub pca_scree: bool,
    pub dispersion: bool,
    pub pvalue_histogram: bool,
    pub inferential_annotations: bool,
    pub top_n: u32,
    pub label_top: u32,
    pub genes: Vec<String>,
    pub width_mm: f64,
    pub height_mm: f64,
}

impl Default for AdditionalPlotsOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            ma: true,
            sample_distance: true,
            mds: true,
            library_size: true,
            expression_distribution: true,
            deg_summary: true,
            deg_dotplot: true,
            gene_expression: true,
            gene_expr_style: "box_jitter".into(),
            upset: true,
            deg_matrix: true,
            pca_scree: true,
            dispersion: true,
            pvalue_histogram: true,
            inferential_annotations: false,
            top_n: 15,
            label_top: 10,
            genes: Vec::new(),
            width_mm: 89.0,
            height_mm: 70.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct PlotsConfig {
    pub formats: Vec<String>,
    pub dpi: u32,
    pub font_family: String,
    pub base_size: f64,
    pub plot_theme: String,
    pub show_grid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_size: Option<f64>,
    pub title_bold: bool,
    pub title_italic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axis_title_size: Option<f64>,
    pub axis_title_bold: bool,
    pub axis_title_italic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axis_text_size: Option<f64>,
    pub axis_text_bold: bool,
    pub axis_text_italic: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legend_text_size: Option<f64>,
    pub group_palette: String,
    pub plot_pad_mm: f64,
    pub label_halo: bool,
    pub legend_gap_mm: f64,
    pub pca: Vec<PcaJob>,
    pub volcano: VolcanoOptions,
    pub additional: AdditionalPlotsOptions,
}

impl Default for PlotsConfig {
    fn default() -> Self {
        Self {
            formats: vec!["png".into()],
            dpi: 300,
            font_family: "Arial".into(),
            base_size: 7.0,
            plot_theme: "bw".into(),
            show_grid: "major".into(),
            title_size: None,
            title_bold: true,
            title_italic: false,
            axis_title_size: None,
            axis_title_bold: false,
            axis_title_italic: false,
            axis_text_size: None,
            axis_text_bold: false,
            axis_text_italic: false,
            legend_text_size: None,
            group_palette: "npg".into(),
            plot_pad_mm: 2.0,
            label_halo: true,
            legend_gap_mm: 0.8,
            pca: vec![PcaJob::default()],
            volcano: VolcanoOptions::default(),
            additional: AdditionalPlotsOptions::default(),
        }
    }
}

/// Full analysis configuration — the params.json contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case", default)]
pub struct RnaSeqConfig {
    pub data_file: String,
    pub output_dir: String,
    pub run_name: String,
    /// Insertion order matters (sample display order); preserved via
    /// serde_json's `preserve_order` feature.
    #[ts(type = "Record<string, string>")]
    #[schemars(schema_with = "crate::json_any_schema")]
    pub sample_labels: serde_json::Map<String, serde_json::Value>,
    /// batch covariate: `{"b1": ["s1","s2"], ...}` (order preserved)
    #[ts(type = "Record<string, string[]>")]
    #[schemars(schema_with = "crate::json_any_schema")]
    pub batch: serde_json::Map<String, serde_json::Value>,
    pub overall_genes: Vec<String>,
    #[ts(type = "Record<string, string[]>")]
    #[schemars(schema_with = "crate::json_any_schema")]
    pub gene_clusters: serde_json::Map<String, serde_json::Value>,
    pub input: InputOptions,
    #[ts(type = "Record<string, string[]>")]
    #[schemars(schema_with = "crate::json_any_schema")]
    pub groups: serde_json::Map<String, serde_json::Value>,
    pub de: DeOptions,
    pub comparisons: Vec<Comparison>,
    pub heatmap: HeatmapStyle,
    pub overall_heatmap: OverallHeatmap,
    pub selected_heatmaps: Vec<SelectedHeatmapJob>,
    pub plots: PlotsConfig,
    /// Runtime-injected by the runner; not part of user-editable config.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<String>>,
}

impl Default for RnaSeqConfig {
    fn default() -> Self {
        Self {
            data_file: String::new(),
            output_dir: String::new(),
            run_name: "auto".into(),
            sample_labels: serde_json::Map::new(),
            batch: serde_json::Map::new(),
            overall_genes: Vec::new(),
            gene_clusters: serde_json::Map::new(),
            input: InputOptions::default(),
            groups: serde_json::Map::new(),
            de: DeOptions::default(),
            comparisons: Vec::new(),
            heatmap: HeatmapStyle::default(),
            overall_heatmap: OverallHeatmap::default(),
            selected_heatmaps: Vec::new(),
            plots: PlotsConfig::default(),
            steps: None,
        }
    }
}

/// Overall-heatmap marker genes (reference-script overall_genes).
pub fn default_marker_genes() -> Vec<String> {
    [
        "RPE65", "MITF", "BEST1", "NANOG", "SOX2", "POU5F1", "PAX6", "PMEL", "RAX", "TYR",
        "OTX2", "TYRP1", "MERTK", "LHX2", "VSX2", "DCT", "RLBP1",
    ]
    .iter()
    .map(|s: &&str| String::from(*s))
    .collect()
}

/// Selected-heatmap gene clusters (reference-script gene_clusters).
pub fn default_gene_clusters() -> serde_json::Map<String, serde_json::Value> {
    let mut map = serde_json::Map::new();
    for (k, v) in [
        ("Transcription", vec!["MITF", "OTX2", "PAX6", "RAX"]),
        ("Melanogenesis", vec!["TYR", "TYRP1", "PMEL", "MLANA"]),
        ("Visual_Cycle", vec!["RPE65", "RDH5", "RLBP1"]),
        ("Phagocytosis", vec!["MERTK", "ITGAV"]),
        ("Ion_Transport", vec!["BEST1", "ATP1A1"]),
        ("Tight_Junctions", vec!["TJP1", "AQP1"]),
        ("Cytoskeleton", vec!["EZR"]),
        ("Secreted", vec!["SERPINF1", "VEGFA"]),
    ] {
        map.insert(
            k.to_string(),
            serde_json::Value::Array(
                v.into_iter().map(|s| serde_json::Value::String(s.to_string())).collect(),
            ),
        );
    }
    map
}

// ── Import / results types ──────────────────────────────────────────────────

/// Import summary returned by `rnaseq_import_counts`.
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct ImportData {
    pub v: u32,
    pub gene_col: String,
    pub sample_cols: Vec<String>,
    #[ts(type = "Record<string, number>")]
    #[schemars(schema_with = "crate::json_any_schema")]
    pub nonzero_counts: serde_json::Map<String, serde_json::Value>,
    /// Per-sample total raw counts (library size).
    #[serde(default)]
    #[ts(type = "Record<string, number>")]
    #[schemars(schema_with = "crate::json_any_schema")]
    pub library_sizes: serde_json::Map<String, serde_json::Value>,
    /// Fraction of sampled numeric cells that are integer-like (0.0..=1.0).
    #[serde(default)]
    pub integer_ratio: f64,
    /// Heuristic gene identifier type ("symbol" | "ensembl" | "entrez" | "unknown").
    #[serde(default)]
    pub id_type_guess: String,
    /// Original source header columns (1-based index matches `input.gene_col`).
    #[serde(default)]
    pub all_columns: Vec<String>,
    #[ts(type = "number")]
    pub total_genes: u64,
    /// First rows of the normalized matrix for preview (column order kept).
    #[ts(type = "Record<string, unknown>[]")]
    #[schemars(schema_with = "crate::json_any_schema")]
    pub preview: Vec<serde_json::Map<String, serde_json::Value>>,
    pub preview_columns: Vec<String>,
    pub source_file: String,
    /// Absolute path of the normalized matrix (cached CSV) if written.
    pub data_file: Option<String>,
    pub converted: bool,
    pub format: Option<String>,
    pub matrix_format: Option<MatrixFormat>,
    pub matrix_format_applied: Option<MatrixFormat>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct ImportRequest {
    pub v: u32,
    pub path: String,
    /// Explicit format hint from the UI; auto-detected when absent.
    pub matrix_format: Option<MatrixFormat>,
    pub gene_col: u32,
    pub drop_empty_gene: bool,
    pub duplicate_genes: DuplicateGenes,
    pub rounding: CountRounding,
    /// When true, write the normalized matrix CSV cache and return its path.
    pub write_normalized_csv: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct ResultFileItem {
    pub v: u32,
    pub name: String,
    pub subdir: String,
    #[ts(type = "number")]
    pub size: u64,
    #[ts(type = "number")]
    pub mtime_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct DeSummaryRow {
    pub v: u32,
    pub comparison: String,
    pub case: String,
    pub control: String,
    pub n_case: u32,
    pub n_control: u32,
    pub path: String,
    pub method: String,
    pub genes_tested: u32,
    pub padj_cutoff: f64,
    pub log2fc_cutoff: f64,
    pub up: u32,
    pub down: u32,
}

/// A run directory under the output base (newest first in listings).
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct RunDirEntry {
    pub v: u32,
    pub path: String,
    pub name: String,
    #[ts(type = "number")]
    pub mtime_ms: i64,
    pub has_de: bool,
    pub has_params: bool,
}

/// Status mirror of the legacy run state machine (UI-side labels).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema,
)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Idle,
    Running,
    Done,
    Failed,
    Cancelled,
}

/// Result of `rnaseq_run` (final terminal payload on the run channel).
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub v: u32,
    #[ts(type = "number")]
    pub task_id: u64,
    pub status: RunStatus,
    pub exit_code: i32,
    pub output_dir: String,
    pub run_name: String,
}

// ── Interactive DE Explorer & Local Enrichment types ────────────────────────

/// One gene row parsed from `DE/DE_<comparison>.csv`.
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct DeGeneRow {
    pub gene: String,
    pub ave_expr: f64,
    pub log2_fc: f64,
    pub log2_fc_unshrunk: Option<f64>,
    pub pvalue: Option<f64>,
    pub padj: Option<f64>,
    pub regulation: String,
    pub mean_control: Option<f64>,
    pub mean_case: Option<f64>,
}

/// Full DE table for one comparison (for interactive explorer / volcano / MA).
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct DeTableData {
    pub v: u32,
    pub comparison: String,
    pub total_rows: u32,
    pub padj_cutoff: f64,
    pub log2fc_cutoff: f64,
    pub control_label: String,
    pub case_label: String,
    pub rows: Vec<DeGeneRow>,
}

/// One sample's expression value for a gene from `data/counts_clean_integer.csv`.
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct GeneExpressionSample {
    pub sample: String,
    pub group: String,
    pub count: f64,
    pub cpm: f64,
    pub log2_cpm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct GeneExpressionSeries {
    pub gene: String,
    pub samples: Vec<GeneExpressionSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct GeneExpressionData {
    pub v: u32,
    pub series: Vec<GeneExpressionSeries>,
}

/// Local offline enrichment engine mode (clusterProfiler ORA vs GSEA).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "snake_case")]
pub enum LocalEnrichMode {
    Ora,
    Gsea,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct LocalEnrichRequest {
    pub v: u32,
    pub run_dir: String,
    pub mode: LocalEnrichMode,
    pub comparison: String,
    pub organism: String,
    pub databases: Vec<String>,
    pub direction: String,
    pub pvalue_cutoff: f64,
    pub qvalue_cutoff: f64,
    pub top_n: u32,
    pub gene_id_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank_metric: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_gs_size: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_gs_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct LocalEnrichTerm {
    pub database: String,
    pub id: String,
    pub description: String,
    pub gene_ratio: String,
    pub pvalue: f64,
    pub padj: f64,
    pub count: u32,
    pub nes: Option<f64>,
    pub direction: String,
    pub genes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct LocalEnrichResult {
    pub v: u32,
    #[ts(type = "number")]
    pub task_id: u64,
    pub status: RunStatus,
    pub mode: LocalEnrichMode,
    pub comparison: String,
    pub organism: String,
    pub saved_dir: Option<String>,
    pub terms: Vec<LocalEnrichTerm>,
    pub plot_files: Vec<String>,
    pub error: Option<String>,
}

/// Interactive PCA sample coordinate row read from `plots/<job>_coords.csv`.
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct PcaPlotPoint {
    pub sample: String,
    pub group: String,
    pub coords: Vec<f64>,
}

/// Interactive PCA payload for the Figure Studio canvas.
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct PcaPlotData {
    pub v: u32,
    pub name: String,
    pub pcs: Vec<String>,
    pub variance: Vec<f64>,
    pub points: Vec<PcaPlotPoint>,
}

/// Single gene row in an interactive heatmap matrix.
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct HeatmapMatrixRow {
    pub gene: String,
    pub group: Option<String>,
    pub values: Vec<f64>,
}

/// Interactive heatmap payload. Correlation is present only when the engine's
/// original correlation matrix is available; it is never inferred from a transformed heatmap.
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "rnaseq/")]
#[serde(rename_all = "camelCase")]
pub struct HeatmapMatrixData {
    pub v: u32,
    pub stem: String,
    pub samples: Vec<String>,
    pub total_rows: u32,
    pub rows: Vec<HeatmapMatrixRow>,
    pub correlation: Option<Vec<Vec<f64>>>,
    pub correlation_method: Option<String>,
}
