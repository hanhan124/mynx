use mynx_contracts::qpcr_run::{PlateFormat, QcCategory, QcConfig, RunDocument, TaskType};
use mynx_qpcr::{
    apply_findings, diagnostics,
    export::save_native_run_file,
    parse_run_file,
    parsers::parse_run_plate,
    run_document::{apply_plate_template, calculate_run_with_reference_channel, resize_plate},
};
use std::{fs::File, io::Write, path::Path};
use zip::{write::SimpleFileOptions, ZipWriter};

fn write_zip(path: &Path, records: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, xml) in records {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn rdml_keeps_names_channels_curves_and_separate_runs() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("experiment.rdml");
    let xml = r#"<rdml xmlns="http://www.rdml.org" version="1.3">
        <dye id="FAM"/><dye id="HEX"/>
        <sample id="Sample &amp; Control"><type>unk</type></sample>
        <target id="Ref"><type>ref</type><dyeId id="HEX"/></target>
        <target id="Marker"><type>toi</type><dyeId id="FAM"/></target>
        <experiment id="Experiment">
            <run id="Plate one"><pcrFormat><rows>8</rows><columns>12</columns><rowLabel>ABC</rowLabel><columnLabel>123</columnLabel></pcrFormat>
                <react id="1"><sample id="Sample &amp; Control"/>
                    <data><tar id="Ref"/><cq>21.5</cq><adp><cyc>1</cyc><fluor>2</fluor></adp>
                        <adp><cyc>40</cyc><fluor>150</fluor></adp></data>
                    <data><tar id="Marker"/><cq>NaN</cq><mdp><tmp>80</tmp><fluor>40</fluor></mdp>
                        <mdp><tmp>81</tmp><fluor>30</fluor></mdp></data>
                </react>
            </run>
            <run id="Plate two"><pcrFormat><rows>16</rows><columns>24</columns><rowLabel>ABC</rowLabel><columnLabel>123</columnLabel></pcrFormat>
                <react id="384"><sample id="Sample &amp; Control"/><data><tar id="Ref"/><cq>27</cq></data></react>
            </run>
        </experiment>
    </rdml>"#;
    write_zip(&path, &[("rdml_data.xml", xml)]);
    let first = parse_run_file(path.to_str().unwrap()).unwrap();
    assert_eq!(first.metadata.run_names, ["Plate one", "Plate two"]);
    assert_eq!(first.plate, PlateFormat::Wells96);
    assert_eq!(
        first.assignments.wells["A01"].sample_name,
        "Sample & Control"
    );
    assert_eq!(first.assignments.wells["A01"].target_for("HEX"), "Ref");
    assert_eq!(first.wells[0].cq_channels["HEX"], Some(21.5));
    assert_eq!(first.wells[0].cq_channels["FAM"], None);
    assert_eq!(first.wells[0].traces["HEX"].amplification[0].rfu, 2.0);
    assert_eq!(first.wells[0].traces["FAM"].melt_curve.len(), 2);
    let second = parse_run_plate(path.to_str().unwrap(), 1).unwrap();
    assert_eq!(second.plate, PlateFormat::Wells384);
    assert_eq!(second.wells[383].position.label(), "P24");
    assert_eq!(second.wells[383].cq_channels["HEX"], Some(27.0));
    assert!(second.wells[0].cq_channels.is_empty());
}

#[test]
fn lightcycler_96_rdml_container_imports_as_read_only_native_data() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("lightcycler.lc96p");
    let xml = r#"<rdml xmlns="http://www.rdml.org" version="1.3">
        <dye id="FAM"/><sample id="Sample"><type>unkn</type></sample>
        <target id="Target"><type>toi</type><dyeId id="FAM"/></target>
        <experiment id="Experiment"><run id="Run">
            <pcrFormat><rows>8</rows><columns>12</columns><rowLabel>ABC</rowLabel><columnLabel>123</columnLabel></pcrFormat>
            <react id="1"><sample id="Sample"/><data><tar id="Target"/><cq>22.5</cq>
                <adp><cyc>1</cyc><fluor>4</fluor></adp></data></react>
        </run></experiment>
    </rdml>"#;
    write_zip(&path, &[("rdml_data.xml", xml)]);

    let run = parse_run_file(path.to_str().unwrap()).unwrap();
    assert_eq!(run.plate, PlateFormat::Wells96);
    assert_eq!(run.assignments.wells["A01"].sample_name, "Sample");
    assert!(run.metadata.native_format.is_none());
}

#[test]
fn bare_rdml_xml_imports_as_read_only_native_data() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("run.xml");
    std::fs::write(
        &path,
        r#"<rdml xmlns="http://www.rdml.org" version="1.3">
            <dye id="FAM"/>
            <sample id="Sample"><type>unkn</type></sample>
            <target id="Target"><type>toi</type><dyeId id="FAM"/></target>
            <experiment id="Experiment"><run id="Run">
                <pcrFormat><rows>8</rows><columns>12</columns><rowLabel>ABC</rowLabel><columnLabel>123</columnLabel></pcrFormat>
                <react id="1"><sample id="Sample"/><data><tar id="Target"/><cq>22.5</cq><adp><cyc>1</cyc><fluor>4</fluor></adp><adp><cyc>40</cyc><fluor>6</fluor></adp></data></react>
            </run></experiment>
        </rdml>"#,
    )
    .unwrap();

    let run = parse_run_file(path.to_str().unwrap()).unwrap();
    assert_eq!(run.wells[0].cq_channels["FAM"], Some(22.5));
    assert!(run.metadata.native_format.is_none());
}

#[test]
fn rdml_native_save_roundtrips_plate_edits_without_changing_curves() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.rdml");
    let output = temp.path().join("edited.rdml");
    let xml = r#"<rdml xmlns="http://www.rdml.org" version="1.3">
        <dye id="FAM"/><dye id="HEX"/>
        <sample id="Sample &amp; Control"><type>unkn</type></sample>
        <target id="Ref"><type>ref</type><dyeId id="HEX"/></target>
        <target id="Marker"><type>toi</type><dyeId id="FAM"/></target>
        <experiment id="Experiment"><run id="Plate one">
            <pcrFormat><rows>8</rows><columns>12</columns><rowLabel>ABC</rowLabel><columnLabel>123</columnLabel></pcrFormat>
            <react id="1"><sample id="Sample &amp; Control"/>
                <data><tar id="Ref"/><cq>21.5</cq><adp><cyc>1</cyc><fluor>2</fluor></adp></data>
                <data><tar id="Marker"/><cq>23.5</cq><mdp><tmp>80</tmp><fluor>40</fluor></mdp></data>
            </react>
        </run></experiment>
    </rdml>"#;
    write_zip(&source, &[("rdml_data.xml", xml)]);

    let mut edited = parse_run_file(source.to_str().unwrap()).unwrap();
    let before = edited.wells[0].traces["FAM"].melt_curve[0].rfu;
    let assignment = edited.assignments.wells.get_mut("A01").unwrap();
    assignment.sample_name = "Edited Sample 1".into();
    assignment.biological_group = "Treatment group".into();
    assignment.task_type = TaskType::Standard;
    assignment.is_calibrator_sample = true;
    assignment.is_reference_gene = true;
    assignment.reference_channels = Some(vec!["HEX".into()]);
    assignment
        .channel_targets
        .insert("FAM".into(), "Edited Marker".into());
    assignment.excluded = true;

    save_native_run_file(&edited, &output, || false).unwrap();
    let mut overwrite = edited.clone();
    overwrite.metadata.source_file = output.to_string_lossy().into_owned();
    save_native_run_file(&overwrite, &output, || false).unwrap();
    let reopened = parse_run_file(output.to_str().unwrap()).unwrap();
    let saved = &reopened.assignments.wells["A01"];
    assert_eq!(saved.sample_name, "Edited Sample 1");
    assert_eq!(saved.biological_group, "Treatment group");
    assert_eq!(saved.task_type, TaskType::Standard);
    assert!(saved.is_calibrator_sample);
    assert!(saved.excluded);
    assert_eq!(saved.target_for("FAM"), "Edited Marker");
    assert_eq!(saved.target_for("HEX"), "Ref");
    assert!(saved.reference_for("HEX"));
    assert!(!saved.reference_for("FAM"));
    assert_eq!(reopened.wells[0].traces["FAM"].melt_curve[0].rfu, before);
}

#[test]
fn unencrypted_pcrd_joins_numeric_wells_without_overwriting_cq() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("experiment.pcrd");
    write_zip(
        &path,
        &[
            (
                "amplification.xml",
                r#"<Run plate="384"><Well id="384" channel="FAM" target="Target" cq="20">
            <AmplificationData><Point cycle="1" rfu="4"/></AmplificationData></Well></Run>"#,
            ),
            (
                "melt.xml",
                r#"<Run><Well id="P24" channel="FAM"><MeltCurve><Point temperature="80" rfu="40"/>
            <Point temperature="81" rfu="27"/></MeltCurve></Well></Run>"#,
            ),
        ],
    );
    let document = parse_run_file(path.to_str().unwrap()).unwrap();
    let well = &document.wells[383];
    assert_eq!(well.cq_channels["FAM"], Some(20.0));
    assert_eq!(well.traces["FAM"].amplification.len(), 1);
    assert_eq!(well.traces["FAM"].melt_curve.len(), 2);
    assert!(resize_plate(document, PlateFormat::Wells96).is_err());
}

fn csv(content: &str) -> RunDocument {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("example.csv");
    std::fs::write(&path, content).unwrap();
    parse_run_file(path.to_str().unwrap()).unwrap()
}

#[test]
fn template_resizes_empty_plate_space_without_replacing_measurements() {
    let document = csv("Well,Sample,Target,Cq\nA1,First,Ref,19\n");
    let expanded = resize_plate(document, PlateFormat::Wells384).unwrap();
    assert_eq!(expanded.wells.len(), 384);
    let edited = apply_plate_template(
        expanded,
        r#"{"v":1,"plate":"wells384","assignments":{
        "templateName":"Reusable","wells":{"A01":{"sampleName":"New","targetName":"Reference",
        "taskType":"unknown","isReferenceGene":true,"isCalibratorSample":true,"excluded":true}}}}"#,
    )
    .unwrap();
    assert_eq!(edited.wells[0].cq_channels["default"], Some(19.0));
    assert_eq!(edited.assignments.wells["A01"].sample_name, "New");
    assert!(!edited.assignments.wells["A01"].excluded);
    assert_eq!(
        resize_plate(edited, PlateFormat::Wells96)
            .unwrap()
            .wells
            .len(),
        96
    );
}

#[test]
fn multiplex_can_use_an_independent_reference_channel() {
    let document = csv("Well,Sample,Target,Dye,Cq\nA1,Control,Ref,HEX,20\nA1,Control,Target,FAM,24\nA2,Treat,Ref,HEX,20\nA2,Treat,Target,FAM,22\n");
    let result =
        calculate_run_with_reference_channel(&document, "FAM", "HEX", "Ref", "Control").unwrap();
    assert_eq!(result.result.chart_series[0].points[1].avg, 4.0);
}

#[test]
fn qc_keeps_measurements_until_the_suggestion_is_confirmed() {
    let document = csv("Well,Sample,Target,Dye,Cq\nA1,Treatment,Target,FAM,20\nA2,Treatment,Target,FAM,20\nA3,Treatment,Target,FAM,22\nA4,NTC,Target,FAM,38\n");
    let report = diagnostics(&document, QcConfig::default());
    let candidate = report
        .findings
        .iter()
        .find(|finding| finding.category == QcCategory::ReplicateOutlier)
        .unwrap();
    let finding_id = candidate.id.clone();
    assert_eq!(candidate.wells[0].label(), "A03");
    assert!(!document.assignments.wells["A03"].excluded);
    let applied = apply_findings(
        RunDocument {
            qc_report: Some(report),
            ..document
        },
        &[finding_id],
    );
    assert!(applied.assignments.wells["A03"].excluded);
    assert_eq!(applied.wells[2].cq_channels["FAM"], Some(22.0));
    assert_eq!(applied.qc_report.unwrap().summary.excluded_wells, 1);
}

#[test]
#[ignore = "uses the public instrument files listed in docs/TASK_PROTOCOL.md"]
fn public_instrument_files() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("MYNX_QPCR_FIXTURES").expect("fixture directory"),
    );
    for (name, plate) in [
        ("7500-real.eds", PlateFormat::Wells96),
        ("qs5-real.eds", PlateFormat::Wells96),
        ("qs-v2-fixture.eds", PlateFormat::Wells384),
    ] {
        let run = parse_run_file(dir.join(name).to_str().unwrap()).unwrap();
        assert_eq!(run.plate, plate, "{name}");
        assert!(
            run.wells.iter().any(|well| !well.cq_channels.is_empty()),
            "{name}"
        );
        let amp = run
            .wells
            .iter()
            .flat_map(|well| well.traces.values())
            .map(|trace| trace.amplification.len())
            .sum::<usize>();
        assert!(amp > 0, "{name} should have recorded amplification");
        println!("{name}: {amp} amplification observations");
    }
    let path = dir.join("BioRad_qPCR_melt.rdml");
    let rdml = parse_run_file(path.to_str().unwrap()).unwrap();
    assert_eq!(rdml.metadata.run_names.len(), 2);
    assert!(rdml
        .wells
        .iter()
        .any(|well| well.cq_channels.values().any(Option::is_some)));
    assert!(rdml
        .wells
        .iter()
        .flat_map(|well| well.traces.values())
        .any(|trace| !trace.melt_curve.is_empty()));
    let second = parse_run_plate(path.to_str().unwrap(), 1).unwrap();
    assert_eq!(second.metadata.run_index, 1);
    let second_cqs: Vec<_> = second
        .wells
        .iter()
        .flat_map(|well| well.cq_channels.values())
        .collect();
    assert!(!second_cqs.is_empty());
    assert!(second_cqs.into_iter().all(Option::is_none));
    assert!(second
        .wells
        .iter()
        .flat_map(|well| well.traces.values())
        .any(|trace| !trace.melt_curve.is_empty()));
    let path = dir.join("cfx-encrypted-real.pcrd");
    let error = parse_run_file(path.to_str().unwrap()).unwrap_err().message;
    assert!(error.contains("加密") && error.contains("RDML"), "{error}");
}
