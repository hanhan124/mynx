//! RunDocument helpers shared by import, diagnostics and the legacy bridge.

use mynx_contracts::qpcr::{
    CalcMethod, CalcOptions, CalcRequest, CellSnapshot, CellValue, PatchValue, RowSnapshot,
    SheetSnapshot,
};
use mynx_contracts::qpcr_run::{
    PlateFormat, QcLevel, RunCalculation, RunDocument, RunPlateTemplate, TaskType, WellAssignment,
    WellData, WellPosition,
};
use mynx_contracts::{task::MynxError, WIRE_VERSION};
use std::collections::HashMap;

use crate::calculate::calculate_with_missing_pairs;
use crate::sheet::{cell, PatchSheetBuf};

pub fn empty_well(position: WellPosition) -> WellData {
    WellData {
        position,
        cq_channels: Default::default(),
        amplification: Vec::new(),
        melt_curve: Vec::new(),
        melt_peaks: Vec::new(),
        traces: Default::default(),
    }
}

pub fn blank_document(plate: PlateFormat, source_file: String) -> RunDocument {
    let mut wells = Vec::with_capacity(plate.well_count());
    let mut assignments = std::collections::BTreeMap::new();
    for row in 0..plate.rows() {
        for column in 0..plate.columns() {
            let position = WellPosition { row, column };
            let label = position.label();
            wells.push(empty_well(position));
            assignments.insert(
                label,
                WellAssignment {
                    sample_name: String::new(),
                    target_name: String::new(),
                    biological_group: String::new(),
                    task_type: mynx_contracts::qpcr_run::TaskType::Unknown,
                    is_reference_gene: false,
                    is_calibrator_sample: false,
                    excluded: false,
                    channel_targets: Default::default(),
                    reference_channels: None,
                },
            );
        }
    }
    RunDocument {
        v: mynx_contracts::WIRE_VERSION,
        metadata: mynx_contracts::qpcr_run::RunMetadata {
            instrument: None,
            source_file,
            native_format: None,
            run_date: None,
            software_version: None,
            warnings: Vec::new(),
            run_index: 0,
            run_names: Vec::new(),
        },
        plate,
        wells,
        assignments: mynx_contracts::qpcr_run::WellAssignments {
            wells: assignments,
            template_name: None,
        },
        qc_report: None,
    }
}

pub fn well_index(plate: PlateFormat, position: WellPosition) -> Option<usize> {
    (position.row < plate.rows() && position.column < plate.columns()).then(|| {
        usize::from(position.row) * usize::from(plate.columns()) + usize::from(position.column)
    })
}

pub fn resize_plate(document: RunDocument, plate: PlateFormat) -> Result<RunDocument, MynxError> {
    if document.plate == plate {
        return Ok(document);
    }
    let mut resized = blank_document(plate, String::new());
    resized.metadata = document.metadata;
    for well in document.wells {
        let label = well.position.label();
        let assignment = document.assignments.wells.get(&label);
        if let Some(index) = well_index(plate, well.position) {
            resized.wells[index] = well;
            if let Some(assignment) = assignment {
                resized.assignments.wells.insert(label, assignment.clone());
            }
        } else if !well.cq_channels.is_empty()
            || !well.traces.is_empty()
            || !well.amplification.is_empty()
            || !well.melt_curve.is_empty()
            || assignment.is_some_and(|value| !empty_assignment(value))
        {
            return Err(MynxError::validation(format!(
                "{label} is outside the selected plate and contains data or an assignment."
            )));
        }
    }
    resized.qc_report = document.qc_report;
    if let Some(report) = &mut resized.qc_report {
        report.summary.total_wells = plate.well_count() as u32;
    }
    Ok(resized)
}

fn empty_assignment(value: &WellAssignment) -> bool {
    value.sample_name.is_empty()
        && value.target_name.is_empty()
        && value.biological_group.is_empty()
        && value.channel_targets.is_empty()
        && value.task_type == TaskType::Unknown
        && !value.excluded
        && !value.is_reference_gene
        && !value.is_calibrator_sample
}

pub fn apply_plate_template(
    mut document: RunDocument,
    json: &str,
) -> Result<RunDocument, MynxError> {
    let template: RunPlateTemplate = serde_json::from_str(json)
        .map_err(|error| MynxError::validation(format!("Invalid plate template: {error}")))?;
    if template.v != WIRE_VERSION || template.plate != document.plate {
        return Err(MynxError::validation(
            "The template version or plate format does not match this run.",
        ));
    }
    for (label, mut assignment) in template.assignments.wells {
        if !WellPosition::parse(&label)
            .is_some_and(|pos| pos.label() == label && well_index(document.plate, pos).is_some())
        {
            return Err(MynxError::validation(format!(
                "Invalid template well: {label}"
            )));
        }
        if empty_assignment(&assignment) {
            continue;
        }
        // Exclusions are experiment decisions, even for templates exported by older versions.
        assignment.excluded = document
            .assignments
            .wells
            .get(&label)
            .is_some_and(|previous| previous.excluded);
        document.assignments.wells.insert(label, assignment);
    }
    document.assignments.template_name = template.assignments.template_name;
    if let Some(report) = &mut document.qc_report {
        report.findings.retain(|finding| finding.user_confirmed);
        report.summary.warnings = report
            .findings
            .iter()
            .filter(|finding| finding.level == QcLevel::Warning)
            .count() as u32;
        report.summary.errors = report
            .findings
            .iter()
            .filter(|finding| finding.level == QcLevel::Error)
            .count() as u32;
        report.summary.reference_gene_recommendation = None;
    }
    Ok(document)
}

/// Convert the editable run into the same three-column shape accepted by the
/// existing qPCR transform stage. Excluded or unassigned wells are omitted.
pub fn export_to_sheet(document: &RunDocument, channel: Option<&str>) -> SheetSnapshot {
    let mut rows = vec![RowSnapshot {
        row: 1,
        cells: vec![
            CellSnapshot {
                col: 1,
                value: CellValue::Text("Sample".into()),
                yellow_fill: false,
            },
            CellSnapshot {
                col: 2,
                value: CellValue::Text("Target".into()),
                yellow_fill: false,
            },
            CellSnapshot {
                col: 3,
                value: CellValue::Text("Cq".into()),
                yellow_fill: false,
            },
        ],
    }];
    let channel = channel.or_else(|| {
        document
            .wells
            .iter()
            .find_map(|well| well.cq_channels.keys().next().map(String::as_str))
    });
    for well in &document.wells {
        let Some(assignment) = document.assignments.wells.get(&well.position.label()) else {
            continue;
        };
        let target = channel.map_or(assignment.target_name.as_str(), |channel| {
            assignment.target_for(channel)
        });
        if assignment.excluded
            || assignment.sample_name.trim().is_empty()
            || target.trim().is_empty()
        {
            continue;
        }
        let cq = channel
            .and_then(|name| well.cq_channels.get(name))
            .copied()
            .flatten();
        rows.push(RowSnapshot {
            row: (rows.len() + 1) as u32,
            cells: vec![
                CellSnapshot {
                    col: 1,
                    value: CellValue::Text(assignment.sample_name.clone()),
                    yellow_fill: false,
                },
                CellSnapshot {
                    col: 2,
                    value: CellValue::Text(target.into()),
                    yellow_fill: false,
                },
                CellSnapshot {
                    col: 3,
                    value: cq
                        .map(CellValue::Num)
                        .unwrap_or(CellValue::Text("Undetermined".into())),
                    yellow_fill: false,
                },
            ],
        });
    }
    SheetSnapshot {
        name: "Data".into(),
        column_count: 3,
        row_count: rows.len() as u32,
        rows,
    }
}

/// Pair reference and target observations in plate order within each sample.
/// An excluded or undetermined observation keeps its slot so it cannot shift
/// later pairings. Controls and channels outside the selection are omitted.
pub fn calculate_run(
    document: &RunDocument,
    channel: &str,
    reference_gene: &str,
    control_group: &str,
) -> Result<RunCalculation, MynxError> {
    calculate_run_with_reference_channel(document, channel, channel, reference_gene, control_group)
}

pub fn calculate_run_with_reference_channel(
    document: &RunDocument,
    channel: &str,
    reference_channel: &str,
    reference_gene: &str,
    control_group: &str,
) -> Result<RunCalculation, MynxError> {
    calculate_documents_with_reference_channel(
        std::slice::from_ref(document),
        channel,
        reference_channel,
        reference_gene,
        control_group,
    )
}

pub fn calculate_experiment_with_reference_channel(
    documents: &[RunDocument],
    channel: &str,
    reference_channel: &str,
    reference_gene: &str,
    control_group: &str,
) -> Result<RunCalculation, MynxError> {
    calculate_documents_with_reference_channel(
        documents,
        channel,
        reference_channel,
        reference_gene,
        control_group,
    )
}

fn calculate_documents_with_reference_channel(
    documents: &[RunDocument],
    channel: &str,
    reference_channel: &str,
    reference_gene: &str,
    control_group: &str,
) -> Result<RunCalculation, MynxError> {
    if documents.is_empty() {
        return Err(MynxError::validation("Add at least one plate before calculating."));
    }
    let mut samples = Vec::new();
    let mut targets = Vec::new();
    let mut observations: HashMap<(&str, &str), Vec<Option<f64>>> = HashMap::new();
    for document in documents {
        // Some raw formats (notably CFX .pcrd) contain curves and assignments
        // but no instrument-computed Cq. Keep those plates available for QC,
        // but don't add empty replicate slots when a separate Cq export is used.
        if !document.wells.iter().any(|well| {
            well.cq_channels.contains_key(channel)
                || well.cq_channels.contains_key(reference_channel)
        }) {
            continue;
        }
        let mut wells = document.wells.iter().collect::<Vec<_>>();
        wells.sort_by_key(|well| (well.position.row, well.position.column));
        for well in wells {
            if well.position.row >= document.plate.rows()
                || well.position.column >= document.plate.columns()
            {
                return Err(MynxError::validation(
                    "A well position is outside the imported plate.",
                ));
            }
            let Some(assignment) = document.assignments.wells.get(&well.position.label()) else {
                continue;
            };
            let sample = assignment.sample_name.as_str();
            if assignment.task_type != TaskType::Unknown || sample.trim().is_empty() {
                continue;
            }
            for selected_channel in [channel, reference_channel]
                .into_iter()
                .take(if channel == reference_channel { 1 } else { 2 })
            {
                let target = assignment.target_for(selected_channel);
                let expected_channel = if target == reference_gene {
                    reference_channel
                } else {
                    channel
                };
                if target.trim().is_empty() || selected_channel != expected_channel {
                    continue;
                }
                if !samples.contains(&sample) {
                    samples.push(sample);
                }
                if !targets.contains(&target) {
                    targets.push(target);
                }
                let value = well
                    .cq_channels
                    .get(selected_channel)
                    .copied()
                    .flatten()
                    .filter(|value| value.is_finite() && !assignment.excluded);
                observations
                    .entry((sample, target))
                    .or_default()
                    .push(value);
            }
        }
    }
    if targets.len() < 2 || !targets.contains(&reference_gene) || !samples.contains(&control_group)
    {
        return Err(MynxError::validation(
            "The selected channels need a reference gene, a target gene, and a calibrator sample.",
        ));
    }
    let repeat_count = observations.values().map(Vec::len).max().unwrap_or(0);
    let mut sheet = PatchSheetBuf::new("Transformed Data");
    let headers = ["Num", "Group"].into_iter().chain(targets.iter().copied());
    sheet.push_row(headers.map(cell::bold_text).collect());
    let mut rows = Vec::new();
    for sample in samples {
        let sample_repeats = targets
            .iter()
            .filter_map(|target| observations.get(&(sample, target)).map(Vec::len))
            .max()
            .unwrap_or(0);
        for index in 0..sample_repeats {
            let mut row = vec![cell::num(sheet.next_row() as f64 - 1.0), cell::text(sample)];
            for target in &targets {
                let cq = observations
                    .get(&(sample, target))
                    .and_then(|values| values.get(index));
                row.push(cq.copied().flatten().map_or_else(cell::empty, cell::num));
            }
            sheet.push_row(row);
        }
    }
    sheet.freeze_y = 1;
    sheet.apply_auto_widths();
    let transformed = sheet.build();
    for (row, data) in transformed.rows.iter().enumerate() {
        let cells = data
            .cells
            .iter()
            .enumerate()
            .map(|(col, cell)| CellSnapshot {
                col: col as u32 + 1,
                value: match &cell.value {
                    PatchValue::Empty => CellValue::Empty,
                    PatchValue::Num(value) => CellValue::Num(*value),
                    PatchValue::Text(value) => CellValue::Text(value.clone()),
                },
                yellow_fill: false,
            })
            .collect();
        rows.push(RowSnapshot {
            row: row as u32 + 1,
            cells,
        });
    }
    let mut result = calculate_with_missing_pairs(
        CalcRequest {
            v: WIRE_VERSION,
            source: SheetSnapshot {
                name: transformed.name.clone(),
                column_count: targets.len() as u32 + 2,
                row_count: rows.len() as u32,
                rows,
            },
            repeat_count: repeat_count as u32,
            ref_gene: reference_gene.to_string(),
            options: CalcOptions {
                method: CalcMethod::ControlRelative,
                control_group: control_group.to_string(),
                ..CalcOptions::default()
            },
            with_charts_sheet: true,
        },
        true,
    )?;
    result.patch.upsert_sheets.insert(0, transformed);
    Ok(RunCalculation {
        v: WIRE_VERSION,
        repeat_count: repeat_count as u32,
        result,
        target_names: targets
            .into_iter()
            .filter(|target| *target != reference_gene)
            .map(str::to_string)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document_with_replicates() -> RunDocument {
        let mut document = blank_document(PlateFormat::Wells96, "fixture.csv".into());
        let reactions = [
            ("Control", "Ref", Some(20.0)),
            ("Control", "Target", Some(24.0)),
            ("Treatment", "Ref", Some(20.0)),
            ("Treatment", "Ref", Some(23.0)),
            ("Treatment", "Ref", Some(21.0)),
            ("Treatment", "Target", Some(23.0)),
            ("Treatment", "Target", Some(26.0)),
            ("Treatment", "Target", Some(22.0)),
            ("No template", "Target", Some(35.0)),
            ("Treatment", "Target", None),
        ];
        for (index, (sample, target, cq)) in reactions.into_iter().enumerate() {
            let well = &mut document.wells[index];
            well.cq_channels.insert("FAM".into(), cq);
            let assignment = document
                .assignments
                .wells
                .get_mut(&well.position.label())
                .unwrap();
            assignment.sample_name = sample.into();
            assignment.target_name = target.into();
            if sample == "No template" {
                assignment.task_type = TaskType::Ntc;
            }
        }
        document
    }

    #[test]
    fn excluded_pair_keeps_later_slots_and_recomputes_the_summary() {
        let mut document = document_with_replicates();
        let before = calculate_run(&document, "FAM", "Ref", "Control").unwrap();
        assert_eq!(before.result.chart_series[0].points[1].avg, 4.0);

        document.assignments.wells.get_mut("A07").unwrap().excluded = true;
        let after = calculate_run(&document, "FAM", "Ref", "Control").unwrap();
        let points = &after.result.chart_series[0].points;
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].avg, 1.0);
        assert_eq!(points[1].avg, 5.0);
        assert!((points[1].stdev - 18.0_f64.sqrt()).abs() < 1e-12);
        assert_eq!(after.repeat_count, 4);
        let summary = &after.result.patch.upsert_sheets[1];
        assert_eq!(summary.name, "Summary_All_Genes");
        let treatment = &summary.rows[2].cells;
        assert!(matches!(treatment[2].value, PatchValue::Num(2.0)));
        assert!(matches!(treatment[3].value, PatchValue::Empty));
        assert!(matches!(treatment[4].value, PatchValue::Num(8.0)));
        assert!(matches!(treatment[5].value, PatchValue::Empty));
        assert_eq!(document.wells[6].cq_channels["FAM"], Some(26.0));
    }

    #[test]
    fn missing_calibrator_pair_cannot_produce_a_result() {
        let mut document = document_with_replicates();
        document.assignments.wells.get_mut("A02").unwrap().excluded = true;
        assert!(calculate_run(&document, "FAM", "Ref", "Control").is_err());
    }

    #[test]
    fn experiment_calculation_combines_matching_samples_across_plates_in_plate_order() {
        fn plate(treatment_target_cq: f64) -> RunDocument {
            let mut document = blank_document(PlateFormat::Wells96, "plate.csv".into());
            let reactions = [
                ("Control", "Ref", 20.0),
                ("Control", "Target", 24.0),
                ("Treatment", "Ref", 20.0),
                ("Treatment", "Target", treatment_target_cq),
            ];
            for (index, (sample, target, cq)) in reactions.into_iter().enumerate() {
                let well = &mut document.wells[index];
                well.cq_channels.insert("FAM".into(), Some(cq));
                let assignment = document
                    .assignments
                    .wells
                    .get_mut(&well.position.label())
                    .unwrap();
                assignment.sample_name = sample.into();
                assignment.target_name = target.into();
            }
            document
        }

        let calculation = calculate_experiment_with_reference_channel(
            &[
                {
                    let mut raw = plate(23.0);
                    for well in &mut raw.wells {
                        well.cq_channels.clear();
                    }
                    raw
                },
                plate(23.0),
                plate(25.0),
            ],
            "FAM",
            "FAM",
            "Ref",
            "Control",
        )
        .unwrap();

        let points = &calculation.result.chart_series[0].points;
        assert_eq!(points[0].name, "Control");
        assert_eq!(points[0].avg, 1.0);
        assert_eq!(points[1].name, "Treatment");
        assert_eq!(points[1].avg, 1.25);
        assert_eq!(calculation.repeat_count, 2);
    }

    #[test]
    fn experiment_calculation_rejects_an_empty_plate_list() {
        assert!(calculate_experiment_with_reference_channel(
            &[], "FAM", "FAM", "Ref", "Control"
        )
        .is_err());
    }

    #[test]
    fn missing_channel_keeps_its_replicate_slot() {
        let mut document = blank_document(PlateFormat::Wells96, "plate.csv".into());
        let reactions = [
            ("Control", "Ref", None),
            ("Control", "Ref", Some(20.0)),
            ("Control", "Target", Some(24.0)),
            ("Control", "Target", Some(24.0)),
            ("Treatment", "Ref", None),
            ("Treatment", "Ref", Some(20.0)),
            ("Treatment", "Target", Some(23.0)),
            ("Treatment", "Target", Some(23.0)),
        ];
        for (index, (sample, target, cq)) in reactions.into_iter().enumerate() {
            let well = &mut document.wells[index];
            if let Some(cq) = cq {
                well.cq_channels.insert("FAM".into(), Some(cq));
            }
            let assignment = document
                .assignments
                .wells
                .get_mut(&well.position.label())
                .unwrap();
            assignment.sample_name = sample.into();
            assignment.target_name = target.into();
        }

        let calculation = calculate_run(&document, "FAM", "Ref", "Control").unwrap();
        let points = &calculation.result.chart_series[0].points;
        assert_eq!(points[0].name, "Control");
        assert_eq!(points[0].avg, 1.0);
        assert_eq!(points[1].name, "Treatment");
        assert_eq!(points[1].avg, 2.0);
        assert_eq!(calculation.repeat_count, 2);
    }

    #[test]
    fn preserves_whitespace_in_sample_and_reference_names() {
        let mut document = document_with_replicates();
        for assignment in document.assignments.wells.values_mut() {
            if assignment.sample_name == "Control" {
                assignment.sample_name = " Control ".into();
            }
            if assignment.target_name == "Ref" {
                assignment.target_name = " Ref ".into();
            }
        }
        let calculation = calculate_run(&document, "FAM", " Ref ", " Control ").unwrap();
        let series = &calculation.result.chart_series[0];
        assert_eq!(series.ref_gene, " Ref ");
        assert_eq!(series.points[0].name, " Control ");
    }
}
