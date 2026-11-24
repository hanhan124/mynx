//! Explainable, per-channel qPCR diagnostics. Suggestions never edit the plate.

use crate::curve::{detect_melt_peaks, median};
use mynx_contracts::{qpcr_run::*, WIRE_VERSION};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

struct Observation<'a> {
    position: WellPosition,
    channel: &'a str,
    sample: &'a str,
    target: &'a str,
    role: TaskType,
    reference: bool,
    cq: Option<f64>,
    trace: Option<&'a WellTrace>,
    legacy_peaks: &'a [MeltPeak],
}

pub fn diagnostics(document: &RunDocument, config: QcConfig) -> QcReport {
    let observations = document
        .wells
        .iter()
        .flat_map(|well| {
            let assignment = document.assignments.wells.get(&well.position.label());
            well.cq_channels.iter().filter_map(move |(channel, cq)| {
                let assignment = assignment.filter(|assignment| !assignment.excluded)?;
                Some(Observation {
                    position: well.position,
                    channel,
                    sample: &assignment.sample_name,
                    target: assignment.target_for(channel),
                    role: assignment.task_type,
                    reference: assignment.reference_for(channel),
                    cq: cq.filter(|value| value.is_finite()),
                    trace: well.traces.get(channel),
                    legacy_peaks: if well.cq_channels.len() == 1 {
                        &well.melt_peaks
                    } else {
                        &[]
                    },
                })
            })
        })
        .collect::<Vec<_>>();
    let mut findings = Vec::new();
    let mut replicates = BTreeMap::<_, Vec<_>>::new();
    let mut melting = BTreeMap::<_, Vec<_>>::new();
    let mut references = BTreeMap::<_, BTreeMap<_, Vec<_>>>::new();

    for item in &observations {
        if let Some(reason) = item.trace.and_then(|trace| trace.vendor_exclusion.as_ref()) {
            findings.push(finding(
                item,
                "instrument",
                QcCategory::VendorExclusion,
                QcLevel::Warning,
                format!("仪器标记该反应：{reason}"),
                format!("Instrument flagged this reaction: {reason}"),
                "review",
                json!({ "reason": reason }),
            ));
        }
        if let Some(cq) = item.cq {
            if item.role == TaskType::Ntc {
                findings.push(finding(
                    item,
                    "ntc",
                    QcCategory::NtcAmplification,
                    QcLevel::Error,
                    format!("无模板对照检出扩增，Cq {cq:.2}"),
                    format!("No-template control amplified at Cq {cq:.2}"),
                    "review",
                    json!({ "cq": cq }),
                ));
            } else if item.role == TaskType::Unknown && cq >= config.low_abundance_cq {
                findings.push(finding(
                    item,
                    "late",
                    QcCategory::LowAbundance,
                    QcLevel::Warning,
                    format!(
                        "Cq {cq:.2} 达到晚期扩增提示阈值 {:.2}",
                        config.low_abundance_cq
                    ),
                    format!(
                        "Cq {cq:.2} meets the late-amplification threshold of {:.2}",
                        config.low_abundance_cq
                    ),
                    "review",
                    json!({ "cq": cq, "threshold": config.low_abundance_cq }),
                ));
            }
            if item.role == TaskType::Unknown
                && !item.sample.trim().is_empty()
                && !item.target.trim().is_empty()
            {
                replicates
                    .entry((item.sample, item.target, item.channel))
                    .or_default()
                    .push((item, cq));
                if item.reference {
                    references
                        .entry((item.target, item.channel))
                        .or_default()
                        .entry(item.sample)
                        .or_default()
                        .push(cq);
                }
            }
        }

        let peak_temperatures = temperatures(item, config.melt_min_peak_height);
        if peak_temperatures.len() > 1 {
            findings.push(finding(
                item,
                "multiple-peaks",
                QcCategory::MeltCurveAnomaly,
                QcLevel::Warning,
                format!("检出 {} 个熔解峰", peak_temperatures.len()),
                format!("{} melt peaks detected", peak_temperatures.len()),
                "review",
                json!({ "peaksC": peak_temperatures }),
            ));
        }
        if let Some(tm) = peak_temperatures
            .first()
            .filter(|_| item.role == TaskType::Unknown && !item.target.trim().is_empty())
        {
            melting
                .entry((item.target, item.channel))
                .or_default()
                .push((item, *tm));
        }
    }

    for group in replicates.into_values().filter(|group| group.len() >= 3) {
        let mut values = group.iter().map(|(_, cq)| *cq).collect::<Vec<_>>();
        let center = median(&mut values).unwrap();
        let mut deviations = values
            .iter()
            .map(|cq| (cq - center).abs())
            .collect::<Vec<_>>();
        let mad = median(&mut deviations).unwrap();
        // An absolute floor prevents small rounding differences from flagging a
        // replicate when the other observations are identical.
        let limit = (1.4826 * config.cq_mad_multiple * mad).max(0.5);
        let candidates = group
            .iter()
            .filter(|(_, cq)| (cq - center).abs() > limit)
            .collect::<Vec<_>>();
        let isolated = candidates.len() == 1;
        for (item, cq) in candidates {
            let action = if isolated { "exclude" } else { "review" };
            findings.push(finding(
                item,
                "replicates",
                QcCategory::ReplicateOutlier,
                QcLevel::Warning,
                format!("复孔 Cq {cq:.2}，组中位数 {center:.2}，MAD {mad:.2}"),
                format!("Replicate Cq {cq:.2}, group median {center:.2}, MAD {mad:.2}"),
                action,
                json!({ "cq": cq, "median": center, "mad": mad, "threshold": limit,
                    "isIsolated": isolated, "replicates": group.iter().map(|(item, cq)| json!({
                        "well": item.position.label(), "cq": cq,
                    })).collect::<Vec<_>>() }),
            ));
        }
    }

    for group in melting.into_values().filter(|group| group.len() >= 3) {
        let mut values = group.iter().map(|(_, value)| *value).collect::<Vec<_>>();
        let center = median(&mut values).unwrap();
        for (item, tm) in group {
            let deviation = (tm - center).abs();
            if deviation > config.tm_deviation_c {
                findings.push(finding(
                    item,
                    "tm",
                    QcCategory::MeltCurveAnomaly,
                    QcLevel::Warning,
                    format!("Tm {tm:.2} °C 偏离同靶标中位数 {center:.2} °C"),
                    format!("Tm {tm:.2} °C differs from the target median of {center:.2} °C"),
                    "exclude",
                    json!({ "tm": tm, "medianTm": center, "deviation": deviation,
                        "threshold": config.tm_deviation_c }),
                ));
            }
        }
    }

    let recommendation = reference_comparison(references, &mut findings);
    let warnings = findings
        .iter()
        .filter(|finding| finding.level == QcLevel::Warning)
        .count() as u32;
    let errors = findings
        .iter()
        .filter(|finding| finding.level == QcLevel::Error)
        .count() as u32;
    QcReport {
        v: WIRE_VERSION,
        timestamp: timestamp(),
        findings,
        summary: QcSummary {
            total_wells: document.wells.len() as u32,
            excluded_wells: excluded_count(document),
            warnings,
            errors,
            reference_gene_recommendation: recommendation,
        },
        config: Some(config),
    }
}

fn temperatures(item: &Observation<'_>, min_height: f64) -> Vec<f64> {
    let fallback = item
        .trace
        .map_or(&[][..], |trace| trace.reported_tm.as_slice());
    let peaks = item
        .trace
        .map_or(item.legacy_peaks, |trace| trace.melt_peaks.as_slice());
    let detected = item
        .trace
        .filter(|trace| !trace.melt_derivative.is_empty())
        .map(|trace| detect_melt_peaks(&trace.melt_derivative, min_height));
    let mut peaks = detected
        .as_deref()
        .unwrap_or(peaks)
        .iter()
        .filter(|peak| peak.height >= min_height)
        .collect::<Vec<_>>();
    peaks.sort_by(|left, right| right.height.total_cmp(&left.height));
    if peaks.is_empty() {
        fallback.to_vec()
    } else {
        peaks.iter().map(|peak| peak.temp_c).collect()
    }
}

type References<'a> = BTreeMap<(&'a str, &'a str), BTreeMap<&'a str, Vec<f64>>>;

fn reference_comparison(
    references: References<'_>,
    findings: &mut Vec<QcFinding>,
) -> Option<String> {
    if references.len() < 2 {
        return None;
    }
    let mut sample_sets = references
        .values()
        .map(|values| values.keys().copied().collect::<BTreeSet<_>>());
    let common = sample_sets.next()?;
    let common = sample_sets.fold(common, |common, next| {
        common.intersection(&next).copied().collect()
    });
    if common.len() < 2 {
        return None;
    }
    let mut ranked = references
        .into_iter()
        .map(|((target, channel), mut values)| {
            let estimates = common
                .iter()
                .map(|sample| median(values.get_mut(sample).unwrap()).unwrap())
                .collect::<Vec<_>>();
            let sd = crate::calculate::sample_stdev(&estimates);
            (sd, target, channel)
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| left.0.total_cmp(&right.0));
    let choice = ranked.first()?.1.to_string();
    let list = ranked
        .iter()
        .map(|(sd, target, channel)| format!("{target} ({channel}, SD {sd:.2})"))
        .collect::<Vec<_>>()
        .join(" · ");
    findings.push(QcFinding {
        id: "reference-comparison".into(), level: QcLevel::Info, category: QcCategory::ReferenceGeneStability,
        wells: vec![], message: format!("共同样本的候选内参 Cq 离散度：{list}"),
        message_en: Some(format!("Reference-candidate Cq variation across shared samples: {list}")),
        details: json!({ "samples": common, "candidates": ranked.iter().map(|(sd, target, channel)|
            json!({ "target": target, "channel": channel, "sampleMedianCqSd": sd })).collect::<Vec<_>>() }).as_object().unwrap().clone(),
        suggested_action: "review".into(), user_confirmed: false,
    });
    Some(choice)
}

fn finding(
    item: &Observation<'_>,
    code: &str,
    category: QcCategory,
    level: QcLevel,
    zh: String,
    en: String,
    action: &str,
    details: Value,
) -> QcFinding {
    let well = item.position.label();
    let label = format!("{well} · {}", item.channel);
    let mut details = details.as_object().cloned().unwrap_or_default();
    details.insert("channel".into(), json!(item.channel));
    details.insert("sample".into(), json!(item.sample));
    details.insert("target".into(), json!(item.target));
    QcFinding {
        id: format!("{code}:{well}:{}", item.channel),
        category,
        level,
        wells: vec![item.position],
        message: format!("{label} · {zh}"),
        message_en: Some(format!("{label} · {en}")),
        details,
        suggested_action: action.into(),
        user_confirmed: false,
    }
}

fn timestamp() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

fn excluded_count(document: &RunDocument) -> u32 {
    document
        .assignments
        .wells
        .values()
        .filter(|assignment| assignment.excluded)
        .count() as u32
}

pub fn apply_findings(mut document: RunDocument, ids: &[String]) -> RunDocument {
    let Some(report) = document.qc_report.as_mut() else {
        return document;
    };
    for finding in &mut report.findings {
        if finding.suggested_action != "exclude" || !ids.contains(&finding.id) {
            continue;
        }
        finding.user_confirmed = true;
        for position in &finding.wells {
            if let Some(assignment) = document.assignments.wells.get_mut(&position.label()) {
                assignment.excluded = true;
            }
        }
    }
    let count = excluded_count(&document);
    if let Some(report) = document.qc_report.as_mut() {
        report.summary.excluded_wells = count;
    }
    document
}
