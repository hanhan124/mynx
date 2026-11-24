use super::archive::{read_zip_entry, replace_zip_entries_verified};
use crate::parsers::parse_eds;
use mynx_contracts::{
    qpcr_run::{RunDocument, TaskType, WellAssignment},
    task::MynxError,
};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use zip::ZipArchive;

const PLATE_SETUP: &str = "setup/plate_setup.json";
const RELATIVE_SETTINGS: &str = "extensions/am.rq/relative_quantification_setting.json";

pub(super) fn export_thermo_eds_json(
    document: &RunDocument,
    output: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<(), MynxError> {
    let source = Path::new(&document.metadata.source_file);
    if document.metadata.run_index != 0 {
        return Err(MynxError::validation("EDS JSON 写回仅支持单运行文件。"));
    }
    if !source
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("eds"))
        || !output
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("eds"))
    {
        return Err(MynxError::validation(
            "Thermo/ABI EDS 原生写回需要使用 .eds 文件。",
        ));
    }
    if document.wells.len() != document.plate.well_count() {
        return Err(MynxError::validation(
            "运行孔数与板型不匹配，无法写回 EDS。",
        ));
    }
    validate_assignment_consistency(document)?;
    if is_cancelled() {
        return Err(MynxError::cancelled());
    }
    let archive =
        ZipArchive::new(std::fs::File::open(source).map_err(|e| MynxError::io(e.to_string()))?)
            .map_err(|error| {
                MynxError::validation(format!("无法读取 Thermo/ABI EDS 容器：{error}"))
            })?;
    if !archive
        .file_names()
        .any(|name| name.eq_ignore_ascii_case(PLATE_SETUP))
    {
        return Err(MynxError::validation(
            "此 EDS 变体没有 setup/plate_setup.json。",
        ));
    }
    let has_relative = archive
        .file_names()
        .any(|name| name.eq_ignore_ascii_case(RELATIVE_SETTINGS));
    let mut plate: Value = serde_json::from_slice(&read_zip_entry(source, PLATE_SETUP)?)
        .map_err(|error| MynxError::validation(format!("无法解析 EDS 板图 JSON：{error}")))?;
    patch_plate_setup(&mut plate, document)?;
    let plate_bytes = serde_json::to_vec(&plate)
        .map_err(|error| MynxError::internal(format!("无法生成 EDS 板图 JSON：{error}")))?;

    let mut replacements = BTreeMap::from([(PLATE_SETUP.to_string(), plate_bytes)]);
    if has_relative {
        let mut settings: Value =
            serde_json::from_slice(&read_zip_entry(source, RELATIVE_SETTINGS)?).map_err(
                |error| MynxError::validation(format!("无法解析 EDS ΔΔCt 设置 JSON：{error}")),
            )?;
        patch_relative_settings(&mut settings, document)?;
        replacements.insert(
            RELATIVE_SETTINGS.to_string(),
            serde_json::to_vec(&settings).map_err(|error| {
                MynxError::internal(format!("无法生成 EDS ΔΔCt 设置 JSON：{error}"))
            })?,
        );
    } else if !reference_targets(document).is_empty() || !calibrator_samples(document).is_empty() {
        return Err(MynxError::validation(
            "此 EDS 文件没有 extensions/am.rq 相对定量设置，内参或校准样本修改无法写回。",
        ));
    }
    drop(archive);
    replace_zip_entries_verified(source, output, &replacements, &is_cancelled, |temp_path| {
        let path = temp_path
            .to_str()
            .ok_or_else(|| MynxError::validation("EDS 输出路径包含无效字符。"))?;
        let verified = parse_eds(path)?;
        validate_roundtrip(document, &verified)
    })
}

fn patch_plate_setup(root: &mut Value, document: &RunDocument) -> Result<(), MynxError> {
    let object = root
        .as_object_mut()
        .ok_or_else(|| MynxError::validation("EDS 板图 JSON 根节点不是对象。"))?;
    let mut samples = take_array(object, "samples")?;
    let mut targets = take_array(object, "targets")?;
    let mut wells = take_array(object, "wells")?;

    let mut sample_records = BTreeMap::<String, (TaskType, String)>::new();
    for (index, well_data) in document.wells.iter().enumerate() {
        let assignment = assignment(document, &well_data.position.label())?;
        if !assignment.sample_name.is_empty() {
            let value = (assignment.task_type, assignment.biological_group.clone());
            if sample_records
                .insert(assignment.sample_name.clone(), value.clone())
                .is_some_and(|previous| previous != value)
            {
                return Err(MynxError::validation(format!(
                    "EDS JSON 将样本类型和生物学分组按样本统一保存；样本 {} 的孔位设置互相冲突。",
                    assignment.sample_name
                )));
            }
        }

        let well = if let Some(well) = wells
            .iter_mut()
            .find(|well| well.get("index").and_then(Value::as_u64) == Some(index as u64))
        {
            well
        } else {
            wells.push(json!({ "index": index as u64 }));
            wells.last_mut().unwrap()
        };
        let well = well
            .as_object_mut()
            .ok_or_else(|| MynxError::validation("EDS well 记录不是对象。"))?;
        well.insert(
            "sampleName".into(),
            Value::String(assignment.sample_name.clone()),
        );
        well.insert("omitted".into(), Value::Bool(assignment.excluded));

        let target_assignments = well
            .entry("targetAssignments")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| MynxError::validation("EDS targetAssignments 字段不是数组。"))?;
        if assignment.target_name.is_empty() && assignment.channel_targets.is_empty() {
            target_assignments.clear();
            continue;
        }
        if target_assignments.is_empty() {
            target_assignments.push(json!({
                "targetName": assignment.target_name,
                "task": task_type_name(assignment.task_type),
            }));
        }
        for target_assignment in target_assignments.iter_mut() {
            let target_assignment = target_assignment
                .as_object_mut()
                .ok_or_else(|| MynxError::validation("EDS target assignment 不是对象。"))?;
            let old_target = target_assignment
                .get("targetName")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let reporter = targets
                .iter()
                .find(|target| target.get("name").and_then(Value::as_str) == Some(&old_target))
                .and_then(|target| target.get("reporter"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let target_name = target_for_reporter(assignment, &reporter, &old_target).to_string();
            target_assignment.insert("targetName".into(), Value::String(target_name.clone()));
            target_assignment.insert(
                "task".into(),
                Value::String(task_type_name(assignment.task_type).into()),
            );
            ensure_target(&mut targets, &target_name, &reporter, &old_target);
        }
    }

    for (name, (task, group)) in sample_records {
        let sample = if let Some(sample) = samples
            .iter_mut()
            .find(|sample| sample.get("name").and_then(Value::as_str) == Some(&name))
        {
            sample
        } else {
            samples.push(json!({ "name": name }));
            samples.last_mut().unwrap()
        };
        let sample = sample
            .as_object_mut()
            .ok_or_else(|| MynxError::validation("EDS sample 记录不是对象。"))?;
        sample.insert("type".into(), Value::String(task_type_name(task).into()));
        if group.is_empty() {
            sample.remove("biogroup");
        } else {
            sample.insert("biogroup".into(), Value::String(group));
        }
    }
    object.insert("samples".into(), Value::Array(samples));
    object.insert("targets".into(), Value::Array(targets));
    object.insert("wells".into(), Value::Array(wells));
    Ok(())
}

fn take_array(object: &mut Map<String, Value>, key: &str) -> Result<Vec<Value>, MynxError> {
    match object.remove(key) {
        Some(Value::Array(values)) => Ok(values),
        Some(_) => Err(MynxError::validation(format!("EDS {key} 字段不是数组。"))),
        None => Ok(Vec::new()),
    }
}

fn ensure_target(targets: &mut Vec<Value>, name: &str, reporter: &str, previous: &str) {
    if targets
        .iter()
        .any(|target| target.get("name").and_then(Value::as_str) == Some(name))
    {
        return;
    }
    let mut entry = targets
        .iter()
        .find(|target| target.get("name").and_then(Value::as_str) == Some(previous))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(Map::new);
    entry.insert("name".into(), Value::String(name.into()));
    if !reporter.is_empty() {
        entry.insert("reporter".into(), Value::String(reporter.into()));
    }
    targets.push(Value::Object(entry));
}

fn patch_relative_settings(root: &mut Value, document: &RunDocument) -> Result<(), MynxError> {
    let object = root
        .as_object_mut()
        .ok_or_else(|| MynxError::validation("EDS ΔΔCt 设置 JSON 根节点不是对象。"))?;
    object.insert(
        "referenceTargets".into(),
        json!(reference_targets(document)),
    );
    object.insert(
        "calibratorSample".into(),
        calibrator_samples(document)
            .first()
            .cloned()
            .map_or(Value::Null, Value::String),
    );
    Ok(())
}

fn validate_assignment_consistency(document: &RunDocument) -> Result<(), MynxError> {
    if calibrator_samples(document).len() > 1 {
        return Err(MynxError::validation(
            "EDS JSON 的 ΔΔCt 设置只接受一个校准样本；请保留一个校准样本后再保存。",
        ));
    }
    let mut samples = BTreeMap::<String, (TaskType, String)>::new();
    for assignment in document.assignments.wells.values() {
        if assignment.sample_name.is_empty() {
            continue;
        }
        let current = (assignment.task_type, assignment.biological_group.clone());
        if samples
            .insert(assignment.sample_name.clone(), current.clone())
            .is_some_and(|previous| previous != current)
        {
            return Err(MynxError::validation(format!(
                "EDS JSON 对样本 {} 只保存一份角色和生物学分组，但孔位赋值不一致。",
                assignment.sample_name
            )));
        }
    }
    Ok(())
}

fn assignment<'a>(
    document: &'a RunDocument,
    position: &str,
) -> Result<&'a WellAssignment, MynxError> {
    document
        .assignments
        .wells
        .get(position)
        .ok_or_else(|| MynxError::validation(format!("EDS 板图缺少孔位 {position} 的赋值记录。")))
}

fn target_for_reporter<'a>(
    assignment: &'a WellAssignment,
    reporter: &str,
    old_target: &str,
) -> &'a str {
    assignment
        .channel_targets
        .get(reporter)
        .or_else(|| {
            assignment
                .channel_targets
                .values()
                .find(|target| target.as_str() == old_target)
        })
        .or_else(|| {
            (assignment.channel_targets.len() == 1)
                .then(|| assignment.channel_targets.values().next())
                .flatten()
        })
        .map_or(assignment.target_name.as_str(), String::as_str)
}

fn task_type_name(task: TaskType) -> &'static str {
    match task {
        TaskType::Unknown => "UNKNOWN",
        TaskType::Standard => "STANDARD",
        TaskType::Ntc => "NTC",
        TaskType::Positive => "POSITIVE CONTROL",
    }
}

fn reference_targets(document: &RunDocument) -> Vec<String> {
    document
        .assignments
        .wells
        .values()
        .filter(|assignment| assignment.is_reference_gene)
        .flat_map(|assignment| {
            if let Some(channels) = &assignment.reference_channels {
                channels
                    .iter()
                    .filter_map(|channel| assignment.channel_targets.get(channel).cloned())
                    .collect()
            } else if assignment.channel_targets.is_empty() {
                vec![assignment.target_name.clone()]
            } else {
                assignment.channel_targets.values().cloned().collect()
            }
        })
        .filter(|target| !target.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn calibrator_samples(document: &RunDocument) -> Vec<String> {
    document
        .assignments
        .wells
        .values()
        .filter(|assignment| assignment.is_calibrator_sample)
        .map(|assignment| assignment.sample_name.clone())
        .filter(|sample| !sample.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn validate_roundtrip(source: &RunDocument, output: &RunDocument) -> Result<(), MynxError> {
    for well in &source.wells {
        let label = well.position.label();
        let expected = assignment(source, &label)?;
        let actual = assignment(output, &label)?;
        if expected.sample_name != actual.sample_name
            || expected.biological_group != actual.biological_group
            || expected.target_name != actual.target_name
            || expected.task_type != actual.task_type
            || expected.excluded != actual.excluded
            || expected.is_reference_gene != actual.is_reference_gene
            || expected.is_calibrator_sample != actual.is_calibrator_sample
            || expected.channel_targets != actual.channel_targets
            || well
                .cq_channels
                .keys()
                .any(|channel| expected.reference_for(channel) != actual.reference_for(channel))
        {
            return Err(MynxError::validation(format!(
                "EDS 回读校验失败：孔位 {label} 的板图设置与 Mynx 不一致，未完成保存。"
            )));
        }
    }
    Ok(())
}
