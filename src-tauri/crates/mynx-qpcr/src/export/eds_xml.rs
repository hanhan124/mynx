use super::archive::{read_zip_entry, replace_zip_entries_verified};
use crate::parsers::parse_eds;
use mynx_contracts::{
    qpcr_run::{RunDocument, TaskType, WellAssignment},
    task::MynxError,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use xmltree::{Element, EmitterConfig, XMLNode};
use zip::ZipArchive;

const PLATE_SETUP: &str = "apldbio/sds/plate_setup.xml";
const ANALYSIS_PROTOCOL: &str = "apldbio/sds/analysis_protocol.xml";
const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const BIOLOGICAL_GROUP_PROPERTY: &str = "MYNX_BIOLOGICAL_GROUP";

pub(super) fn export_thermo_eds_xml(
    document: &RunDocument,
    output: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<(), MynxError> {
    let source = Path::new(&document.metadata.source_file);
    if !source
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("eds"))
        || !output
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("eds"))
    {
        return Err(MynxError::validation(
            "Thermo/ABI EDS 原生写回需要以 .eds 文件为来源和输出。",
        ));
    }
    if document.metadata.run_index != 0 {
        return Err(MynxError::validation(
            "此 EDS 写回适配器只支持单运行文件；多运行文件不会被修改。",
        ));
    }
    validate_document(document)?;
    if is_cancelled() {
        return Err(MynxError::cancelled());
    }
    let metadata = std::fs::metadata(source).map_err(|error| MynxError::io(error.to_string()))?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err(MynxError::validation("EDS 文件超过 128 MiB 的写回限制。"));
    }
    let archive =
        ZipArchive::new(std::fs::File::open(source).map_err(|e| MynxError::io(e.to_string()))?)
            .map_err(|error| {
                MynxError::validation(format!("无法读取 Thermo/ABI EDS 容器：{error}"))
            })?;
    if archive
        .file_names()
        .any(|name| name.eq_ignore_ascii_case("setup/plate_setup.json"))
    {
        return Err(MynxError::validation(
            "此 EDS 使用 QuantStudio JSON 布局；请使用 JSON 版写回适配器。",
        ));
    }
    if !archive
        .file_names()
        .any(|name| name.eq_ignore_ascii_case(PLATE_SETUP))
    {
        return Err(MynxError::validation(
            "此 EDS 变体没有可识别的 plate_setup.xml，已拒绝原生写回。",
        ));
    }

    let mut plate = Element::parse(read_zip_entry(source, PLATE_SETUP)?.as_slice())
        .map_err(|error| MynxError::validation(format!("无法解析 EDS 板图 XML：{error}")))?;
    patch_plate_setup(&mut plate, document)?;
    let mut plate_bytes = Vec::new();
    plate
        .write_with_config(
            &mut plate_bytes,
            EmitterConfig::new()
                .write_document_declaration(true)
                .perform_indent(false),
        )
        .map_err(|error| MynxError::validation(format!("无法生成 EDS 板图 XML：{error}")))?;

    let has_protocol = archive
        .file_names()
        .any(|name| name.eq_ignore_ascii_case(ANALYSIS_PROTOCOL));
    let protocol_bytes = if has_protocol {
        Some(read_zip_entry(source, ANALYSIS_PROTOCOL)?)
    } else {
        None
    };
    let patched_protocol = if let Some(bytes) = protocol_bytes {
        let mut protocol = Element::parse(bytes.as_slice()).map_err(|error| {
            MynxError::validation(format!("无法解析 EDS 分析设置 XML：{error}"))
        })?;
        patch_relative_quantification(&mut protocol, document)?;
        let mut bytes = Vec::new();
        protocol
            .write_with_config(
                &mut bytes,
                EmitterConfig::new()
                    .write_document_declaration(true)
                    .perform_indent(false),
            )
            .map_err(|error| {
                MynxError::validation(format!("无法生成 EDS 分析设置 XML：{error}"))
            })?;
        Some(bytes)
    } else {
        let references = reference_targets(document);
        let calibrators = calibrator_samples(document);
        if !references.is_empty() || !calibrators.is_empty() {
            return Err(MynxError::validation(
                "此 EDS 文件没有可编辑的 ΔΔCt 分析设置，内参或校准样本修改无法写回。",
            ));
        }
        None
    };

    let mut replacements = BTreeMap::from([(PLATE_SETUP.to_string(), plate_bytes)]);
    if let Some(protocol) = patched_protocol {
        replacements.insert(ANALYSIS_PROTOCOL.to_string(), protocol);
    }
    drop(archive);
    replace_zip_entries_verified(source, output, &replacements, &is_cancelled, |temp_path| {
        let path = temp_path
            .to_str()
            .ok_or_else(|| MynxError::validation("EDS 输出路径包含无效字符。"))?;
        let verified = parse_eds(path)?;
        validate_roundtrip(document, &verified)
    })?;
    Ok(())
}

fn validate_document(document: &RunDocument) -> Result<(), MynxError> {
    if document.wells.len() != document.plate.well_count() {
        return Err(MynxError::validation(
            "运行孔数与板型不匹配，无法写回 EDS。",
        ));
    }
    if document.plate != mynx_contracts::qpcr_run::PlateFormat::Wells96
        && document.plate != mynx_contracts::qpcr_run::PlateFormat::Wells384
    {
        return Err(MynxError::validation(
            "Thermo/ABI EDS 仅支持 96/384 孔板写回。",
        ));
    }
    let calibrators = calibrator_samples(document);
    if calibrators.len() > 1 {
        return Err(MynxError::validation(
            "Thermo/ABI EDS 的 ΔΔCt 设置只接受一个校准样本。",
        ));
    }
    if reference_targets(document).len() > 1 {
        return Err(MynxError::validation(
            "此 Thermo/ABI EDS 变体只支持一个内参靶标；多个候选内参仍可在 Mynx 中比较，但不能写入单一 EDS 内参字段。",
        ));
    }
    Ok(())
}

fn patch_plate_setup(root: &mut Element, document: &RunDocument) -> Result<(), MynxError> {
    let sample_map = feature_map_mut(root, "sample")
        .ok_or_else(|| MynxError::validation("EDS 板图缺少 sample FeatureMap。"))?;
    for (index, well) in document.wells.iter().enumerate() {
        let assignment = assignment_for(document, well.position.label().as_str())?;
        let value = ensure_feature_value(sample_map, index as u32, "Sample")?;
        let item = ensure_child(value, "FeatureItem");
        let sample = ensure_child(item, "Sample");
        set_text(ensure_child(sample, "Name"), &assignment.sample_name);
        set_biological_group(sample, &assignment.biological_group);
    }

    let detector_map = feature_map_mut(root, "detector-task")
        .ok_or_else(|| MynxError::validation("EDS 板图缺少 detector-task FeatureMap。"))?;
    for (index, well) in document.wells.iter().enumerate() {
        let assignment = assignment_for(document, well.position.label().as_str())?;
        let value = ensure_feature_value(detector_map, index as u32, "DetectorTaskList")?;
        let item = ensure_child(value, "FeatureItem");
        let list = ensure_child(item, "DetectorTaskList");
        let tasks = list
            .children
            .iter_mut()
            .filter_map(XMLNode::as_mut_element)
            .filter(|element| element.name == "DetectorTask")
            .collect::<Vec<_>>();
        if assignment.target_name.is_empty() && assignment.channel_targets.is_empty() {
            list.children.retain(|node| {
                node.as_element()
                    .is_none_or(|element| element.name != "DetectorTask")
            });
            continue;
        }
        if tasks.is_empty() {
            return Err(MynxError::validation(format!(
                "孔位 {} 没有原有检测通道；当前 EDS 写回器不会猜测染料和淬灭剂。",
                well.position.label()
            )));
        }
        for task in tasks {
            let detector = child_mut(task, "Detector").ok_or_else(|| {
                MynxError::validation(format!(
                    "孔位 {} 的 EDS DetectorTask 缺少 Detector 节点。",
                    well.position.label()
                ))
            })?;
            let reporter = child_text(detector, "Reporter").unwrap_or_default();
            let old_target = child_text(detector, "Name").unwrap_or_default();
            let target = target_for_reporter(assignment, &reporter, &old_target);
            set_text(ensure_child(detector, "Name"), target);
            let task_name = task_type_name(assignment.task_type);
            set_text(ensure_child(task, "Task"), task_name);
        }
    }

    let wells = ensure_child(root, "Wells");
    for (index, well) in document.wells.iter().enumerate() {
        let mut node_index = wells.children.iter().position(|node| {
            node.as_element().is_some_and(|element| {
                element.name == "Well"
                    && child_text(element, "Index").as_deref() == Some(&index.to_string())
            })
        });
        if node_index.is_none() {
            let mut well_node = Element::new("Well");
            push_text(&mut well_node, "Index", &index.to_string());
            push_text(&mut well_node, "IsOmit", "false");
            wells.children.push(XMLNode::Element(well_node));
            node_index = Some(wells.children.len() - 1);
        }
        let node = wells.children[node_index.unwrap()]
            .as_mut_element()
            .expect("new or existing Well element");
        let assignment = assignment_for(document, well.position.label().as_str())?;
        set_text(
            ensure_child(node, "IsOmit"),
            if assignment.excluded { "true" } else { "false" },
        );
    }
    Ok(())
}

fn patch_relative_quantification(
    root: &mut Element,
    document: &RunDocument,
) -> Result<(), MynxError> {
    let references = reference_targets(document);
    let calibrators = calibrator_samples(document);
    let settings = root
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|element| element.name == "JaxbAnalysisSettings")
        .collect::<Vec<_>>();
    let ddct = settings.into_iter().find(|settings| {
        child_text(settings, "Type").is_some_and(|value| value.ends_with("IDDCtAnalysisSettings"))
    });
    let Some(ddct) = ddct else {
        if !references.is_empty() || !calibrators.is_empty() {
            return Err(MynxError::validation(
                "此 EDS 运行没有 IDDCtAnalysisSettings；请在仪器软件中先启用 ΔΔCt 分析，再编辑内参或校准样本。",
            ));
        }
        return Ok(());
    };
    set_protocol_value(
        ddct,
        "EndogenousControl",
        references.first().map(String::as_str),
    );
    set_protocol_value(ddct, "Calibrator", calibrators.first().map(String::as_str));
    Ok(())
}

fn set_protocol_value(settings: &mut Element, name: &str, value: Option<&str>) {
    let values = settings
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|element| element.name == "JaxbSettingValue")
        .collect::<Vec<_>>();
    let existing = values
        .into_iter()
        .find(|item| child_text(item, "Name").as_deref() == Some(name));
    match (existing, value) {
        (Some(item), Some(value)) => {
            if let Some(value_node) = child_mut(item, "JaxbValueItem") {
                set_text(ensure_child(value_node, "StringValue"), value);
                value_node.attributes.insert("type".into(), "String".into());
            }
        }
        (Some(_item), None) => {
            settings.children.retain(|node| {
                node.as_element().is_none_or(|element| {
                    !(element.name == "JaxbSettingValue"
                        && child_text(element, "Name").as_deref() == Some(name))
                })
            });
        }
        (None, _) => {}
    }
}

fn set_biological_group(sample: &mut Element, group: &str) {
    let properties = sample
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|element| element.name == "CustomProperty")
        .collect::<Vec<_>>();
    let existing = properties.into_iter().find(|property| {
        child_text(property, "Property").as_deref() == Some(BIOLOGICAL_GROUP_PROPERTY)
    });
    if group.is_empty() {
        sample.children.retain(|node| {
            node.as_element().is_none_or(|element| {
                !(element.name == "CustomProperty"
                    && child_text(element, "Property").as_deref()
                        == Some(BIOLOGICAL_GROUP_PROPERTY))
            })
        });
    } else if let Some(existing) = existing {
        set_text(ensure_child(existing, "Value"), group);
    } else {
        let mut property = Element::new("CustomProperty");
        push_text(&mut property, "Property", BIOLOGICAL_GROUP_PROPERTY);
        push_text(&mut property, "Value", group);
        sample.children.push(XMLNode::Element(property));
    }
}

fn feature_map_mut<'a>(root: &'a mut Element, id: &str) -> Option<&'a mut Element> {
    root.children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|element| element.name == "FeatureMap")
        .find(|map| {
            map.children
                .iter()
                .filter_map(XMLNode::as_element)
                .find(|feature| feature.name == "Feature")
                .and_then(|feature| child_text(feature, "Id"))
                .as_deref()
                == Some(id)
        })
}

fn ensure_feature_value<'a>(
    map: &'a mut Element,
    index: u32,
    child_name: &str,
) -> Result<&'a mut Element, MynxError> {
    if let Some(found) = map.children.iter().position(|node| {
        node.as_element().is_some_and(|element| {
            element.name == "FeatureValue"
                && child_text(element, "Index").and_then(|value| value.parse::<u32>().ok())
                    == Some(index)
        })
    }) {
        return Ok(map.children[found].as_mut_element().unwrap());
    }
    let mut value = Element::new("FeatureValue");
    push_text(&mut value, "Index", &index.to_string());
    let mut item = Element::new("FeatureItem");
    item.children
        .push(XMLNode::Element(Element::new(child_name)));
    value.children.push(XMLNode::Element(item));
    map.children.push(XMLNode::Element(value));
    Ok(map.children.last_mut().unwrap().as_mut_element().unwrap())
}

fn ensure_child<'a>(parent: &'a mut Element, name: &str) -> &'a mut Element {
    if let Some(index) = parent.children.iter().position(|node| {
        node.as_element()
            .is_some_and(|element| element.name == name)
    }) {
        return parent.children[index].as_mut_element().unwrap();
    }
    parent.children.push(XMLNode::Element(Element::new(name)));
    parent
        .children
        .last_mut()
        .unwrap()
        .as_mut_element()
        .unwrap()
}

fn child_mut<'a>(parent: &'a mut Element, name: &str) -> Option<&'a mut Element> {
    let index = parent.children.iter().position(|node| {
        node.as_element()
            .is_some_and(|element| element.name == name)
    })?;
    parent.children[index].as_mut_element()
}

fn child_text(parent: &Element, name: &str) -> Option<String> {
    parent
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .find(|element| element.name == name)
        .and_then(|element| element.get_text().map(|value| value.into_owned()))
}

fn set_text(element: &mut Element, value: &str) {
    element.children.clear();
    element.children.push(XMLNode::Text(value.to_string()));
}

fn push_text(parent: &mut Element, name: &str, value: &str) {
    let mut child = Element::new(name);
    child.children.push(XMLNode::Text(value.to_string()));
    parent.children.push(XMLNode::Element(child));
}

fn assignment_for<'a>(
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
    let targets = &assignment.channel_targets;
    targets
        .get(reporter)
        .or_else(|| {
            targets
                .values()
                .find(|target| target.as_str() == old_target)
        })
        .or_else(|| {
            (targets.len() == 1)
                .then(|| targets.values().next())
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
        let expected = assignment_for(source, &label)?;
        let actual = assignment_for(output, &label)?;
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
                "EDS 回读校验失败：孔位 {label} 的板图、内参或校准设置与 Mynx 不一致，未完成保存。"
            )));
        }
    }
    Ok(())
}
