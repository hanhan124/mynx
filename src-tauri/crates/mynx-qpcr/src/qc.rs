//! Explainable QC suggestions. Findings never mutate assignments until the
//! caller explicitly applies their ids.

use crate::curve::{analyze_melt_curve, median};
use mynx_contracts::qpcr_run::*;
use serde_json::json;
use std::collections::BTreeMap;

fn finding_id(category: QcCategory, positions: &[WellPosition]) -> String {
    let suffix = positions.iter().map(|position| position.label()).collect::<Vec<_>>().join(",");
    format!("{:?}:{}", category, suffix)
}

pub fn diagnostics(document: &RunDocument, config: QcConfig) -> QcReport {
    let mut findings = Vec::new();
    let mut groups: BTreeMap<(String, String), Vec<&WellData>> = BTreeMap::new();
    for well in &document.wells {
        let Some(assignment) = document.assignments.wells.get(&well.position.label()) else { continue; };
        if assignment.excluded || assignment.sample_name.is_empty() || assignment.target_name.is_empty() { continue; }
        if assignment.task_type == TaskType::Ntc {
            if well.cq_channels.values().any(|cq| cq.is_some()) {
                findings.push(QcFinding { id: finding_id(QcCategory::NtcAmplification, &[well.position]), level: QcLevel::Error, category: QcCategory::NtcAmplification, wells: vec![well.position], message: format!("{} 检测到 NTC 扩增", well.position.label()), details: BTreeMap::from([(String::from("position"), json!(well.position.label()))]).into_iter().collect(), suggested_action: "review".into(), user_confirmed: false });
            }
        }
        groups.entry((assignment.sample_name.clone(), assignment.target_name.clone())).or_default().push(well);
        if let Some(cq) = well.cq_channels.values().find_map(|value| *value) {
            if cq >= config.low_abundance_cq {
                findings.push(QcFinding { id: finding_id(QcCategory::LowAbundance, &[well.position]), level: QcLevel::Warning, category: QcCategory::LowAbundance, wells: vec![well.position], message: format!("{} Cq {:.2} 接近检出限", well.position.label(), cq), details: BTreeMap::from([(String::from("cq"), json!(cq))]).into_iter().collect(), suggested_action: "review".into(), user_confirmed: false });
            }
        }
    }
    for wells in groups.values() {
        let Some(channel) = wells.iter().flat_map(|well| well.cq_channels.keys()).next().cloned() else { continue; };
        if wells.len() < 3 { continue; }
        let mut values = wells.iter().filter_map(|well| well.cq_channels.get(&channel).and_then(|value| *value)).collect::<Vec<_>>();
        let Some(center) = median(&mut values) else { continue; };
        let mut deviations = wells.iter().filter_map(|well| well.cq_channels.get(&channel).and_then(|value| *value).map(|value| (value - center).abs())).collect::<Vec<_>>();
        let mad = median(&mut deviations).unwrap_or(0.0);
        let limit = if mad > f64::EPSILON { config.cq_mad_multiple * mad } else { 1.0 };
        for well in wells {
            let Some(cq) = well.cq_channels.get(&channel).and_then(|value| *value) else { continue; };
            if (cq - center).abs() > limit {
                findings.push(QcFinding { id: finding_id(QcCategory::ReplicateOutlier, &[well.position]), level: QcLevel::Warning, category: QcCategory::ReplicateOutlier, wells: vec![well.position], message: format!("{} Cq {:.2} 偏离复孔中位数 {:.2}", well.position.label(), cq, center), details: BTreeMap::from([(String::from("cq"), json!(cq)), (String::from("median"), json!(center)), (String::from("mad"), json!(mad))]).into_iter().collect(), suggested_action: "exclude".into(), user_confirmed: false });
            }
        }
    }
    for well in &document.wells {
        if well.melt_curve.len() < 3 { continue; }
        let (_, peaks) = analyze_melt_curve(&well.melt_curve.iter().map(|point| (point.temp_c, point.rfu)).collect::<Vec<_>>(), config.melt_min_peak_height);
        if peaks.len() > 1 {
            findings.push(QcFinding { id: finding_id(QcCategory::MeltCurveAnomaly, &[well.position]), level: QcLevel::Warning, category: QcCategory::MeltCurveAnomaly, wells: vec![well.position], message: format!("{} 熔解曲线检测到 {} 个峰", well.position.label(), peaks.len()), details: BTreeMap::from([(String::from("peakCount"), json!(peaks.len()))]).into_iter().collect(), suggested_action: "review".into(), user_confirmed: false });
        }
    }
    let excluded = document.assignments.wells.values().filter(|assignment| assignment.excluded).count() as u32;
    let warnings = findings.iter().filter(|finding| finding.level == QcLevel::Warning).count() as u32;
    let errors = findings.iter().filter(|finding| finding.level == QcLevel::Error).count() as u32;
    QcReport { v: mynx_contracts::WIRE_VERSION, timestamp: chrono_like_now(), findings, summary: QcSummary { total_wells: document.wells.len() as u32, excluded_wells: excluded, warnings, errors, reference_gene_recommendation: None } }
}

fn chrono_like_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_secs().to_string()).unwrap_or_else(|_| "0".into())
}

pub fn apply_findings(mut document: RunDocument, ids: &[String]) -> RunDocument {
    let Some(report) = document.qc_report.as_mut() else { return document; };
    for finding in &mut report.findings {
        if !ids.iter().any(|id| id == &finding.id) { continue; }
        finding.user_confirmed = true;
        if finding.suggested_action == "exclude" { for position in &finding.wells { if let Some(assignment) = document.assignments.wells.get_mut(&position.label()) { assignment.excluded = true; } } }
    }
    document
}
