//! RunDocument helpers shared by import, diagnostics and the legacy bridge.

use mynx_contracts::qpcr::{CellSnapshot, CellValue, RowSnapshot, SheetSnapshot};
use mynx_contracts::qpcr_run::{PlateFormat, RunDocument, WellAssignment, WellData, WellPosition};

pub fn empty_well(position: WellPosition) -> WellData {
    WellData { position, cq_channels: Default::default(), amplification: Vec::new(), melt_curve: Vec::new(), melt_peaks: Vec::new() }
}

pub fn blank_document(plate: PlateFormat, source_file: String) -> RunDocument {
    let mut wells = Vec::with_capacity(plate.well_count());
    let mut assignments = std::collections::BTreeMap::new();
    for row in 0..plate.rows() {
        for column in 0..plate.columns() {
            let position = WellPosition { row, column };
            let label = position.label();
            wells.push(empty_well(position));
            assignments.insert(label, WellAssignment {
                sample_name: String::new(), target_name: String::new(),
                task_type: mynx_contracts::qpcr_run::TaskType::Unknown,
                is_reference_gene: false, is_calibrator_sample: false, excluded: false,
            });
        }
    }
    RunDocument {
        v: mynx_contracts::WIRE_VERSION,
        metadata: mynx_contracts::qpcr_run::RunMetadata { instrument: None, source_file, run_date: None, software_version: None, warnings: Vec::new() },
        plate, wells, assignments: mynx_contracts::qpcr_run::WellAssignments { wells: assignments, template_name: None }, qc_report: None,
    }
}

pub fn replace_well(document: &mut RunDocument, well: WellData) {
    if let Some(existing) = document.wells.iter_mut().find(|item| item.position == well.position) { *existing = well; }
    else { document.wells.push(well); }
}

/// Convert the editable run into the same three-column shape accepted by the
/// existing qPCR transform stage. Excluded or unassigned wells are omitted.
pub fn export_to_sheet(document: &RunDocument, channel: Option<&str>) -> SheetSnapshot {
    let mut rows = vec![RowSnapshot { row: 1, cells: vec![
        CellSnapshot { col: 1, value: CellValue::Text("Sample".into()), yellow_fill: false },
        CellSnapshot { col: 2, value: CellValue::Text("Target".into()), yellow_fill: false },
        CellSnapshot { col: 3, value: CellValue::Text("Cq".into()), yellow_fill: false },
    ]}];
    let channel = channel.or_else(|| document.wells.iter().find_map(|well| well.cq_channels.keys().next().map(String::as_str)));
    for well in &document.wells {
        let Some(assignment) = document.assignments.wells.get(&well.position.label()) else { continue; };
        if assignment.excluded || assignment.sample_name.trim().is_empty() || assignment.target_name.trim().is_empty() { continue; }
        let cq = channel.and_then(|name| well.cq_channels.get(name)).copied().flatten();
        rows.push(RowSnapshot { row: (rows.len() + 1) as u32, cells: vec![
            CellSnapshot { col: 1, value: CellValue::Text(assignment.sample_name.clone()), yellow_fill: false },
            CellSnapshot { col: 2, value: CellValue::Text(assignment.target_name.clone()), yellow_fill: false },
            CellSnapshot { col: 3, value: cq.map(CellValue::Num).unwrap_or(CellValue::Text("Undetermined".into())), yellow_fill: false },
        ]});
    }
    SheetSnapshot { name: "Data".into(), column_count: 3, row_count: rows.len() as u32, rows }
}
