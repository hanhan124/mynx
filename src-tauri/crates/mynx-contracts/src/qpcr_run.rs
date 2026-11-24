//! Contracts for raw qPCR runs.  The raw instrument observations live beside
//! user assignments so editing a plate never rewrites the imported source.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

use crate::qpcr::CalcResult;

fn default_wire_version() -> u32 {
    crate::WIRE_VERSION
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub enum PlateFormat {
    Wells96,
    Wells384,
}

impl PlateFormat {
    pub fn rows(self) -> u8 {
        match self {
            Self::Wells96 => 8,
            Self::Wells384 => 16,
        }
    }
    pub fn columns(self) -> u8 {
        match self {
            Self::Wells96 => 12,
            Self::Wells384 => 24,
        }
    }
    pub fn well_count(self) -> usize {
        self.rows() as usize * self.columns() as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub enum NativeRunFormat {
    CfxPcrd,
    ThermoEdsXml,
    ThermoEdsJson,
    Rdml,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct WellPosition {
    pub row: u8,
    pub column: u8,
}

impl WellPosition {
    pub fn new(row: u8, column: u8) -> Option<Self> {
        (row < 16 && column < 24).then_some(Self { row, column })
    }
    pub fn label(self) -> String {
        format!("{}{:02}", (b'A' + self.row) as char, self.column as u16 + 1)
    }
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().trim_start_matches('#');
        let mut chars = value.chars();
        let row = chars.next()?.to_ascii_uppercase();
        if !row.is_ascii_uppercase() {
            return None;
        }
        let number = chars.as_str().trim_start_matches('0').parse::<u8>().ok()?;
        Self::new(row as u8 - b'A', number.checked_sub(1)?)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct RunMetadata {
    pub instrument: Option<String>,
    pub source_file: String,
    #[serde(default)]
    pub native_format: Option<NativeRunFormat>,
    pub run_date: Option<String>,
    pub software_version: Option<String>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub run_index: u32,
    #[serde(default)]
    pub run_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct AmplificationPoint {
    pub cycle: f64,
    pub rfu: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct MeltPoint {
    pub temp_c: f64,
    pub rfu: f64,
    pub derivative: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct MeltPeak {
    pub temp_c: f64,
    pub height: f64,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct WellData {
    pub position: WellPosition,
    pub cq_channels: BTreeMap<String, Option<f64>>,
    pub amplification: Vec<AmplificationPoint>,
    pub melt_curve: Vec<MeltPoint>,
    pub melt_peaks: Vec<MeltPeak>,
    #[serde(default)]
    pub traces: BTreeMap<String, WellTrace>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct WellTrace {
    pub amplification: Vec<AmplificationPoint>,
    pub melt_curve: Vec<MeltPoint>,
    // Instrument-exported derivative when the archive does not contain melt RFU.
    pub melt_derivative: Vec<DerivativePoint>,
    pub melt_peaks: Vec<MeltPeak>,
    pub reported_tm: Vec<f64>,
    pub vendor_exclusion: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct DerivativePoint {
    pub temp_c: f64,
    pub derivative: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub enum TaskType {
    Unknown,
    Standard,
    Ntc,
    Positive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct WellAssignment {
    pub sample_name: String,
    pub target_name: String,
    #[schemars(description = "Optional biological group used by instrument formats such as CFX.")]
    #[serde(default)]
    pub biological_group: String,
    pub task_type: TaskType,
    pub is_reference_gene: bool,
    pub is_calibrator_sample: bool,
    pub excluded: bool,
    #[serde(default)]
    pub channel_targets: BTreeMap<String, String>,
    #[serde(default)]
    pub reference_channels: Option<Vec<String>>,
}

impl WellAssignment {
    pub fn target_for(&self, channel: &str) -> &str {
        self.channel_targets
            .get(channel)
            .map_or(self.target_name.as_str(), String::as_str)
    }

    pub fn reference_for(&self, channel: &str) -> bool {
        self.is_reference_gene
            && self
                .reference_channels
                .as_ref()
                .is_none_or(|channels| channels.iter().any(|name| name == channel))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct WellAssignments {
    pub wells: BTreeMap<String, WellAssignment>,
    pub template_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct RunDocument {
    #[serde(default = "default_wire_version")]
    pub v: u32,
    pub metadata: RunMetadata,
    pub plate: PlateFormat,
    pub wells: Vec<WellData>,
    pub assignments: WellAssignments,
    pub qc_report: Option<QcReport>,
}

/// A Mynx project that combines independent instrument plates for one analysis.
/// Each source run remains intact so edits can still be saved to its own format.
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct QpcrExperimentDocument {
    #[serde(default = "default_wire_version")]
    pub v: u32,
    pub name: String,
    pub plates: Vec<QpcrExperimentPlate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub enum QpcrPlateSource {
    VendorRaw,
    ExportedResults,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct QpcrExperimentPlate {
    pub id: String,
    pub source: QpcrPlateSource,
    pub document: RunDocument,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct RunCalculation {
    pub v: u32,
    pub repeat_count: u32,
    pub result: CalcResult,
    #[serde(default)]
    pub target_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct RunPlateTemplate {
    pub v: u32,
    pub plate: PlateFormat,
    pub assignments: WellAssignments,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase", default)]
pub struct RunTableColumns {
    pub well: Option<u32>,
    pub sample: Option<u32>,
    pub target: Option<u32>,
    pub cq: Option<u32>,
    pub channel: Option<u32>,
    pub role: Option<u32>,
    pub cycle: Option<u32>,
    pub temperature: Option<u32>,
    pub rfu: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct RunTableMapping {
    pub sheet: String,
    // Zero-based index in the returned table preview.
    pub header_row: u32,
    pub columns: RunTableColumns,
    pub plate: Option<PlateFormat>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct RunTablePreview {
    pub sheet_names: Vec<String>,
    pub sheet: String,
    pub rows: Vec<Vec<String>>,
    pub suggested_mapping: Option<RunTableMapping>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub enum QcLevel {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub enum QcCategory {
    ReplicateOutlier,
    MeltCurveAnomaly,
    NtcAmplification,
    LowAbundance,
    ReferenceGeneStability,
    VendorExclusion,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct QcFinding {
    pub id: String,
    pub level: QcLevel,
    pub category: QcCategory,
    pub wells: Vec<WellPosition>,
    pub message: String,
    #[serde(default)]
    pub message_en: Option<String>,
    #[ts(type = "Record<string, unknown>")]
    #[schemars(schema_with = "crate::json_any_schema")]
    pub details: serde_json::Map<String, serde_json::Value>,
    pub suggested_action: String,
    pub user_confirmed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct QcSummary {
    pub total_wells: u32,
    pub excluded_wells: u32,
    pub warnings: u32,
    pub errors: u32,
    pub reference_gene_recommendation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase")]
pub struct QcReport {
    pub v: u32,
    pub timestamp: String,
    pub findings: Vec<QcFinding>,
    pub summary: QcSummary,
    #[serde(default)]
    pub config: Option<QcConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "qpcr_run/")]
#[serde(rename_all = "camelCase", default)]
pub struct QcConfig {
    pub tm_deviation_c: f64,
    pub cq_mad_multiple: f64,
    pub low_abundance_cq: f64,
    pub melt_min_peak_height: f64,
}

impl Default for QcConfig {
    fn default() -> Self {
        Self {
            tm_deviation_c: 1.0,
            cq_mad_multiple: 2.5,
            low_abundance_cq: 38.0,
            melt_min_peak_height: 0.0,
        }
    }
}
