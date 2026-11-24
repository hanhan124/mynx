use super::archive::{read_zip_entry, replace_zip_entries_verified};
use crate::parsers::parse_run_plate;
use mynx_contracts::{
    qpcr_run::{RunDocument, TaskType, WellAssignment},
    task::MynxError,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Write,
    path::Path,
};
use xmltree::{Element, EmitterConfig, XMLNode};
use zip::ZipArchive;

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_XML_BYTES: u64 = 256 * 1024 * 1024;
const BIOLOGICAL_GROUP_PROPERTY: &str = "MynxBiologicalGroup";
const CALIBRATOR_PROPERTY: &str = "MynxCalibrator";

pub(super) fn export_rdml(
    document: &RunDocument,
    output: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<(), MynxError> {
    let source = Path::new(&document.metadata.source_file);
    if !source.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("rdml") || extension.eq_ignore_ascii_case("rdm")
    }) || !output.extension().is_some_and(|extension| {
        extension.eq_ignore_ascii_case("rdml") || extension.eq_ignore_ascii_case("rdm")
    }) {
        return Err(MynxError::validation(
            "RDML 原生写回需要以 .rdml/.rdm 文件为来源和输出。",
        ));
    }
    if document.wells.len() != document.plate.well_count() {
        return Err(MynxError::validation(
            "运行孔数与板型不匹配，无法写回 RDML。",
        ));
    }
    if is_cancelled() {
        return Err(MynxError::cancelled());
    }
    let source_size = std::fs::metadata(source)
        .map_err(|error| MynxError::io(error.to_string()))?
        .len();
    if source_size > MAX_FILE_BYTES {
        return Err(MynxError::validation("RDML 文件超过 128 MiB 的写回限制。"));
    }

    let entry_name = rdml_entry(source)?;
    let mut root = if let Some(entry) = &entry_name {
        let xml = read_zip_entry(source, entry)?;
        Element::parse(xml.as_slice())
            .map_err(|error| MynxError::validation(format!("无法解析 RDML XML：{error}")))?
    } else {
        let bytes = std::fs::read(source).map_err(|error| MynxError::io(error.to_string()))?;
        parse_rdml_xml(&bytes)?
    };
    if local_name(&root.name) != "rdml" {
        return Err(MynxError::validation("RDML 根元素不是 <rdml>。"));
    }
    patch_rdml(&mut root, document)?;
    let mut xml = Vec::new();
    root.write_with_config(
        &mut xml,
        EmitterConfig::new()
            .write_document_declaration(true)
            .perform_indent(false),
    )
    .map_err(|error| MynxError::validation(format!("无法生成 RDML XML：{error}")))?;
    if xml.len() as u64 > MAX_XML_BYTES {
        return Err(MynxError::validation(
            "RDML XML 解压后超过 256 MiB 的写回限制。",
        ));
    }
    if let Some(entry_name) = entry_name {
        let replacements = BTreeMap::from([(entry_name, xml)]);
        replace_zip_entries_verified(source, output, &replacements, &is_cancelled, |temp_path| {
            validate_output(document, temp_path)
        })?;
    } else {
        persist_bytes(output, &xml, &is_cancelled, |temp_path| {
            validate_output(document, temp_path)
        })?;
    }
    Ok(())
}

fn validate_output(document: &RunDocument, path: &Path) -> Result<(), MynxError> {
    let path = path
        .to_str()
        .ok_or_else(|| MynxError::validation("RDML 输出路径包含无效字符。"))?;
    let verified = parse_run_plate(path, document.metadata.run_index)?;
    validate_roundtrip(document, &verified)
}

fn rdml_entry(source: &Path) -> Result<Option<String>, MynxError> {
    let file = File::open(source).map_err(|error| MynxError::io(error.to_string()))?;
    let Ok(mut archive) = ZipArchive::new(file) else {
        return Ok(None);
    };
    if archive.len() > 4096 {
        return Err(MynxError::validation("RDML ZIP 容器条目过多，已拒绝写回。"));
    }
    for index in 0..archive.len() {
        let raw = archive
            .by_index_raw(index)
            .map_err(|error| MynxError::validation(error.to_string()))?;
        let name = raw.name().to_string();
        if raw.is_dir() || raw.size() > MAX_XML_BYTES {
            continue;
        }
        if raw.encrypted() {
            return Err(MynxError::validation(
                "此 RDML ZIP 包含加密 XML 条目，Mynx 无法写回。",
            ));
        }
        drop(raw);
        let bytes = read_zip_entry(source, &name)?;
        if Element::parse(bytes.as_slice()).is_ok_and(|root| local_name(&root.name) == "rdml") {
            return Ok(Some(name));
        }
    }
    Err(MynxError::validation(
        "RDML ZIP 中未找到根元素为 <rdml> 的 XML 条目。",
    ))
}

fn parse_rdml_xml(bytes: &[u8]) -> Result<Element, MynxError> {
    Element::parse(bytes)
        .map_err(|error| MynxError::validation(format!("无法解析 RDML XML：{error}")))
}

fn patch_rdml(root: &mut Element, document: &RunDocument) -> Result<(), MynxError> {
    let selected_run_index = document.metadata.run_index as usize;
    let run_count = count_descendants(root, "run");
    if selected_run_index >= run_count {
        return Err(MynxError::validation("RDML 文件中找不到所选运行。"));
    }
    let sample_metadata = sample_metadata(document)?;
    let reference_targets = reference_targets(document);
    let all_target_names = target_names(document);
    let target_dyes = root_target_dyes(root);
    let target_dye_assignments =
        assigned_target_dyes(root, document, selected_run_index, &target_dyes)?;

    for (name, (task, group, calibrator)) in &sample_metadata {
        let external_uses = run_uses_id(root, "sample", name, Some(selected_run_index));
        let sample = if let Some(sample) = direct_child_by_id_mut(root, "sample", name) {
            sample
        } else {
            let mut sample = Element::new(&qualified_name(root, "sample"));
            sample.attributes.insert("id".into(), name.clone());
            insert_root_definition(
                root,
                sample,
                &["target", "thermalCyclingConditions", "experiment"],
            );
            direct_child_by_id_mut(root, "sample", name).unwrap()
        };
        let old_role = child_text(sample, "type").map(|value| value.trim().to_string());
        let desired_role = rdml_sample_type(*task);
        let old_group = annotation_value(sample, BIOLOGICAL_GROUP_PROPERTY);
        let old_calibrator = annotation_value(sample, CALIBRATOR_PROPERTY);
        if external_uses > 0
            && (old_role.as_deref() != Some(desired_role)
                || old_group.as_deref().unwrap_or_default() != group
                || (old_calibrator.as_deref() == Some("true")) != *calibrator)
        {
            return Err(MynxError::validation(format!(
                "RDML 样本 {name} 同时被其他运行引用；修改其角色或生物学分组会影响其他运行，已拒绝写回。"
            )));
        }
        set_single_child_text(sample, "type", desired_role);
        set_annotation(sample, BIOLOGICAL_GROUP_PROPERTY, group);
        set_annotation(
            sample,
            CALIBRATOR_PROPERTY,
            if *calibrator { "true" } else { "false" },
        );
    }

    let mut target_roles = BTreeMap::<String, bool>::new();
    for target in all_target_names {
        target_roles.insert(target.clone(), reference_targets.contains(&target));
        let external_uses = run_uses_id(root, "target", &target, Some(selected_run_index));
        let target_node = if let Some(target) = direct_child_by_id_mut(root, "target", &target) {
            target
        } else {
            let mut target_node = Element::new(&qualified_name(root, "target"));
            target_node.attributes.insert("id".into(), target.clone());
            if let Some(dye) = target_dye_assignments.get(&target) {
                let mut dye_id = Element::new(&qualified_name(&target_node, "dyeId"));
                dye_id.attributes.insert("id".into(), dye.clone());
                target_node.children.push(XMLNode::Element(dye_id));
            }
            insert_root_definition(
                root,
                target_node,
                &["thermalCyclingConditions", "experiment"],
            );
            direct_child_by_id_mut(root, "target", &target).unwrap()
        };
        let old_reference = child_text(target_node, "type").as_deref() == Some("ref");
        let is_reference = reference_targets.contains(&target);
        if external_uses > 0 && old_reference != is_reference {
            return Err(MynxError::validation(format!(
                "RDML 靶标 {target} 同时被其他运行引用；修改其内参类型会影响其他运行，已拒绝写回。"
            )));
        }
        set_single_child_text(
            target_node,
            "type",
            if is_reference { "ref" } else { "toi" },
        );
        if let Some(dye) = target_dye_assignments.get(&target) {
            let existing_dye = child(target_node, "dyeId")
                .and_then(|node| node.attributes.get("id"))
                .cloned();
            if external_uses > 0 && existing_dye.as_deref() != Some(dye.as_str()) {
                return Err(MynxError::validation(format!(
                    "RDML 靶标 {target} 同时被其他运行引用，不能更改其染料通道。"
                )));
            }
            set_reference_id(target_node, "dyeId", dye);
        }
    }

    let run = nth_descendant_mut(root, "run", selected_run_index)
        .ok_or_else(|| MynxError::validation("RDML 文件中找不到所选运行。"))?;
    let mut seen = BTreeSet::new();
    for reaction in run.children.iter_mut().filter_map(XMLNode::as_mut_element) {
        if local_name(&reaction.name) != "react" {
            continue;
        }
        let Some(id) = reaction.attributes.get("id").cloned() else {
            continue;
        };
        let Some((row, column)) =
            rdml_position(&id, document.plate.rows(), document.plate.columns())
        else {
            continue;
        };
        if row >= document.plate.rows() || column >= document.plate.columns() {
            return Err(MynxError::validation(format!(
                "RDML 孔位 {id} 超出当前板型，已拒绝写回。"
            )));
        }
        let position = mynx_contracts::qpcr_run::WellPosition { row, column };
        let label = position.label();
        let assignment = assignment(document, &label)?;
        if assignment.sample_name.is_empty() {
            return Err(MynxError::validation(format!(
                "RDML 要求每个已建反应引用一个样本；孔位 {label} 的样本名为空，无法安全写回。"
            )));
        }
        set_reference_id(reaction, "sample", &assignment.sample_name);
        for data in reaction
            .children
            .iter_mut()
            .filter_map(XMLNode::as_mut_element)
        {
            if local_name(&data.name) != "data" {
                continue;
            }
            let tar = child_mut(data, "tar").ok_or_else(|| {
                MynxError::validation(format!("RDML 孔位 {label} 的 data 缺少 tar 靶标引用。"))
            })?;
            let old_target = tar.attributes.get("id").cloned().unwrap_or_default();
            let dye = target_dyes
                .get(&old_target)
                .map(String::as_str)
                .unwrap_or_default();
            let target = target_for_reporter(assignment, dye, &old_target);
            if target.is_empty() {
                return Err(MynxError::validation(format!(
                    "RDML 孔位 {label} 的靶标名为空，无法安全写回。"
                )));
            }
            tar.attributes.insert("id".into(), target.to_string());
            set_exclusion(data, assignment.excluded);
        }
        seen.insert(label);
    }
    if seen.is_empty() {
        return Err(MynxError::validation(
            "所选 RDML 运行没有可识别的板孔反应。",
        ));
    }
    Ok(())
}

fn sample_metadata(
    document: &RunDocument,
) -> Result<BTreeMap<String, (TaskType, String, bool)>, MynxError> {
    let mut samples = BTreeMap::new();
    for assignment in document.assignments.wells.values() {
        if assignment.sample_name.is_empty() {
            continue;
        }
        let value = (
            assignment.task_type,
            assignment.biological_group.clone(),
            assignment.is_calibrator_sample,
        );
        if samples
            .insert(assignment.sample_name.clone(), value.clone())
            .is_some_and(|previous| previous != value)
        {
            return Err(MynxError::validation(format!(
                "RDML 按样本保存角色、分组和校准样本标记；样本 {} 的孔位设置不一致。",
                assignment.sample_name
            )));
        }
    }
    Ok(samples)
}

fn reference_targets(document: &RunDocument) -> BTreeSet<String> {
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
        .collect()
}

fn target_names(document: &RunDocument) -> BTreeSet<String> {
    document
        .assignments
        .wells
        .values()
        .flat_map(|assignment| {
            if assignment.channel_targets.is_empty() {
                vec![assignment.target_name.clone()]
            } else {
                assignment.channel_targets.values().cloned().collect()
            }
        })
        .filter(|target| !target.is_empty())
        .collect()
}

fn root_target_dyes(root: &Element) -> BTreeMap<String, String> {
    root.children
        .iter()
        .filter_map(XMLNode::as_element)
        .filter(|element| local_name(&element.name) == "target")
        .filter_map(|target| {
            let id = target.attributes.get("id")?.clone();
            let dye = target
                .children
                .iter()
                .filter_map(XMLNode::as_element)
                .find(|element| local_name(&element.name) == "dyeId")
                .and_then(|element| element.attributes.get("id"))?
                .clone();
            Some((id, dye))
        })
        .collect()
}

fn assigned_target_dyes(
    root: &Element,
    document: &RunDocument,
    run_index: usize,
    original_dyes: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, MynxError> {
    let run = nth_descendant(root, "run", run_index)
        .ok_or_else(|| MynxError::validation("RDML 文件中找不到所选运行。"))?;
    let mut result = BTreeMap::new();
    for reaction in run.children.iter().filter_map(XMLNode::as_element) {
        if local_name(&reaction.name) != "react" {
            continue;
        }
        let Some(id) = reaction.attributes.get("id") else {
            continue;
        };
        let Some((row, column)) =
            rdml_position(id, document.plate.rows(), document.plate.columns())
        else {
            continue;
        };
        if row >= document.plate.rows() || column >= document.plate.columns() {
            continue;
        }
        let position = mynx_contracts::qpcr_run::WellPosition { row, column }.label();
        let assignment = assignment(document, &position)?;
        for data in reaction.children.iter().filter_map(XMLNode::as_element) {
            if local_name(&data.name) != "data" {
                continue;
            }
            let Some(old_target) =
                child(data, "tar").and_then(|target| target.attributes.get("id"))
            else {
                continue;
            };
            let dye = original_dyes.get(old_target);
            let target =
                target_for_reporter(assignment, dye.map_or("", String::as_str), old_target);
            if target.is_empty() {
                continue;
            }
            if let Some(dye) = dye {
                if result
                    .insert(target.to_string(), dye.clone())
                    .is_some_and(|previous| previous != *dye)
                {
                    return Err(MynxError::validation(format!(
                        "RDML 靶标 {target} 被分配到多个染料通道，不能无损写回。"
                    )));
                }
            }
        }
    }
    Ok(result)
}

fn insert_root_definition(root: &mut Element, definition: Element, before: &[&str]) {
    let index = root
        .children
        .iter()
        .position(|node| {
            node.as_element()
                .is_some_and(|element| before.contains(&local_name(&element.name)))
        })
        .unwrap_or(root.children.len());
    root.children.insert(index, XMLNode::Element(definition));
}

fn run_uses_id(root: &Element, element: &str, id: &str, excluded_run: Option<usize>) -> usize {
    fn count_in(element_node: &Element, kind: &str, id: &str) -> usize {
        let mut count = 0;
        for node in &element_node.children {
            let Some(child) = node.as_element() else {
                continue;
            };
            if local_name(&child.name) == kind
                && child.attributes.get("id").is_some_and(|value| value == id)
            {
                count += 1;
            }
            count += count_in(child, kind, id);
        }
        count
    }
    let mut run_index = 0;
    let mut total = 0;
    for experiment in root.children.iter().filter_map(XMLNode::as_element) {
        if local_name(&experiment.name) != "experiment" {
            continue;
        }
        for run in experiment.children.iter().filter_map(XMLNode::as_element) {
            if local_name(&run.name) != "run" {
                continue;
            }
            if Some(run_index) != excluded_run {
                total += count_in(run, element, id);
            }
            run_index += 1;
        }
    }
    total
}

fn rdml_position(id: &str, rows: u8, columns: u8) -> Option<(u8, u8)> {
    if let Ok(number) = id.parse::<u16>() {
        let index = number.checked_sub(1)? as usize;
        let columns = usize::from(columns);
        let row = index / columns;
        let column = index % columns;
        return (row < usize::from(rows)).then_some((row as u8, column as u8));
    }
    let position = mynx_contracts::qpcr_run::WellPosition::parse(id)?;
    Some((position.row, position.column))
}

fn nth_descendant_mut<'a>(
    element: &'a mut Element,
    name: &str,
    index: usize,
) -> Option<&'a mut Element> {
    fn visit<'a>(
        current: &'a mut Element,
        name: &str,
        wanted: usize,
        seen: &mut usize,
    ) -> Option<&'a mut Element> {
        for child in &mut current.children {
            let XMLNode::Element(child) = child else {
                continue;
            };
            if local_name(&child.name) == name {
                if *seen == wanted {
                    return Some(child);
                }
                *seen += 1;
            }
            if let Some(found) = visit(child, name, wanted, seen) {
                return Some(found);
            }
        }
        None
    }
    visit(element, name, index, &mut 0)
}

fn nth_descendant<'a>(element: &'a Element, name: &str, index: usize) -> Option<&'a Element> {
    fn visit<'a>(
        current: &'a Element,
        name: &str,
        wanted: usize,
        seen: &mut usize,
    ) -> Option<&'a Element> {
        for child in current.children.iter().filter_map(XMLNode::as_element) {
            if local_name(&child.name) == name {
                if *seen == wanted {
                    return Some(child);
                }
                *seen += 1;
            }
            if let Some(found) = visit(child, name, wanted, seen) {
                return Some(found);
            }
        }
        None
    }
    visit(element, name, index, &mut 0)
}

fn count_descendants(element: &Element, name: &str) -> usize {
    element
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .map(|child| usize::from(local_name(&child.name) == name) + count_descendants(child, name))
        .sum()
}

fn direct_child_by_id_mut<'a>(
    root: &'a mut Element,
    name: &str,
    id: &str,
) -> Option<&'a mut Element> {
    let index = root.children.iter().position(|node| {
        node.as_element().is_some_and(|element| {
            local_name(&element.name) == name
                && element
                    .attributes
                    .get("id")
                    .is_some_and(|value| value == id)
        })
    })?;
    root.children[index].as_mut_element()
}

fn qualified_name(parent: &Element, local: &str) -> String {
    parent.name.split_once(':').map_or_else(
        || local.to_string(),
        |(prefix, _)| format!("{prefix}:{local}"),
    )
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn child_mut<'a>(parent: &'a mut Element, name: &str) -> Option<&'a mut Element> {
    let index = parent.children.iter().position(|node| {
        node.as_element()
            .is_some_and(|element| local_name(&element.name) == name)
    })?;
    parent.children[index].as_mut_element()
}

fn child<'a>(parent: &'a Element, name: &str) -> Option<&'a Element> {
    parent
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .find(|element| local_name(&element.name) == name)
}

fn child_text(parent: &Element, name: &str) -> Option<String> {
    parent
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .find(|element| local_name(&element.name) == name)
        .and_then(|element| element.get_text().map(|value| value.into_owned()))
}

fn set_single_child_text(parent: &mut Element, name: &str, value: &str) {
    let mut first = None;
    parent.children.retain(|node| {
        if node
            .as_element()
            .is_some_and(|element| local_name(&element.name) == name)
        {
            if first.is_none() {
                first = Some(node.clone());
            }
            false
        } else {
            true
        }
    });
    let mut element = first
        .and_then(|node| match node {
            XMLNode::Element(element) => Some(element),
            _ => None,
        })
        .unwrap_or_else(|| Element::new(&qualified_name(parent, name)));
    element.children.clear();
    element.children.push(XMLNode::Text(value.to_string()));
    let insertion = parent
        .children
        .iter()
        .position(|node| node.as_element().is_some())
        .unwrap_or(0);
    parent.children.insert(insertion, XMLNode::Element(element));
}

fn set_reference_id(parent: &mut Element, name: &str, value: &str) {
    if let Some(child) = child_mut(parent, name) {
        child.attributes.insert("id".into(), value.to_string());
    } else {
        let mut child = Element::new(&qualified_name(parent, name));
        child.attributes.insert("id".into(), value.to_string());
        parent.children.insert(0, XMLNode::Element(child));
    }
}

fn annotation_value(sample: &Element, property: &str) -> Option<String> {
    sample
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .filter(|element| local_name(&element.name) == "annotation")
        .find(|annotation| child_text(annotation, "property").as_deref() == Some(property))
        .and_then(|annotation| child_text(annotation, "value"))
}

fn set_annotation(sample: &mut Element, property: &str, value: &str) {
    let index = sample.children.iter().position(|node| {
        node.as_element().is_some_and(|element| {
            local_name(&element.name) == "annotation"
                && child_text(element, "property").as_deref() == Some(property)
        })
    });
    if let Some(index) = index {
        if value.is_empty() || value == "false" {
            sample.children.remove(index);
        } else if let Some(annotation) = sample.children[index].as_mut_element() {
            if let Some(value_node) = child_mut(annotation, "value") {
                value_node.children.clear();
                value_node.children.push(XMLNode::Text(value.to_string()));
            }
        }
    } else if !value.is_empty() && value != "false" {
        let mut annotation = Element::new(&qualified_name(sample, "annotation"));
        append_text(&mut annotation, "property", property);
        append_text(&mut annotation, "value", value);
        sample.children.push(XMLNode::Element(annotation));
    }
}

fn append_text(parent: &mut Element, name: &str, value: &str) {
    let mut child = Element::new(&qualified_name(parent, name));
    child.children.push(XMLNode::Text(value.to_string()));
    parent.children.push(XMLNode::Element(child));
}

fn set_exclusion(data: &mut Element, excluded: bool) {
    if excluded {
        if let Some(excl) = child_mut(data, "excl") {
            excl.children.clear();
            excl.children.push(XMLNode::Text("Excluded in Mynx".into()));
        } else {
            append_text(data, "excl", "Excluded in Mynx");
        }
    } else {
        data.children.retain(|node| {
            node.as_element()
                .is_none_or(|element| local_name(&element.name) != "excl")
        });
    }
}

fn rdml_sample_type(task: TaskType) -> &'static str {
    match task {
        TaskType::Unknown => "unkn",
        TaskType::Standard => "std",
        TaskType::Ntc => "ntc",
        TaskType::Positive => "pos",
    }
}

fn target_for_reporter<'a>(assignment: &'a WellAssignment, dye: &str, old_target: &str) -> &'a str {
    assignment
        .channel_targets
        .get(dye)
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

fn assignment<'a>(
    document: &'a RunDocument,
    position: &str,
) -> Result<&'a WellAssignment, MynxError> {
    document
        .assignments
        .wells
        .get(position)
        .ok_or_else(|| MynxError::validation(format!("RDML 板图缺少孔位 {position} 的赋值记录。")))
}

fn validate_roundtrip(source: &RunDocument, output: &RunDocument) -> Result<(), MynxError> {
    for well in &source.wells {
        let label = well.position.label();
        let expected = assignment(source, &label)?;
        let actual = assignment(output, &label)?;
        let mut mismatches: Vec<String> = Vec::new();
        if expected.sample_name != actual.sample_name {
            mismatches.push("sample".into());
        }
        if expected.biological_group != actual.biological_group {
            mismatches.push(format!(
                "biological group (saved as {:?}, expected {:?})",
                actual.biological_group, expected.biological_group
            ));
        }
        if expected.target_name != actual.target_name {
            mismatches.push("target".into());
        }
        if expected.task_type != actual.task_type {
            mismatches.push("task".into());
        }
        if expected.excluded != actual.excluded {
            mismatches.push("exclude".into());
        }
        if expected.is_reference_gene != actual.is_reference_gene {
            mismatches.push("reference flag".into());
        }
        if expected.is_calibrator_sample != actual.is_calibrator_sample {
            mismatches.push(format!(
                "calibrator flag (saved as {}, expected {})",
                actual.is_calibrator_sample, expected.is_calibrator_sample
            ));
        }
        if expected.channel_targets != actual.channel_targets {
            mismatches.push("channel targets".into());
        }
        if well
            .cq_channels
            .keys()
            .any(|channel| expected.reference_for(channel) != actual.reference_for(channel))
        {
            mismatches.push("reference channels".into());
        }
        if !mismatches.is_empty() {
            return Err(MynxError::validation(format!(
                "RDML 回读校验失败：孔位 {label} 的 {} 与 Mynx 不一致，未完成保存。",
                mismatches.join("、")
            )));
        }
    }
    Ok(())
}

fn persist_bytes(
    output: &Path,
    bytes: &[u8],
    is_cancelled: &impl Fn() -> bool,
    verify: impl FnOnce(&Path) -> Result<(), MynxError>,
) -> Result<(), MynxError> {
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let suffix = output
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| format!(".{extension}"))
        .unwrap_or_default();
    let mut builder = tempfile::Builder::new();
    if !suffix.is_empty() {
        builder.suffix(&suffix);
    }
    let mut temp = builder
        .tempfile_in(parent)
        .map_err(|error| MynxError::io(error.to_string()))?;
    temp.write_all(bytes)
        .map_err(|error| MynxError::io(error.to_string()))?;
    temp.as_file_mut()
        .sync_all()
        .map_err(|error| MynxError::io(error.to_string()))?;
    verify(temp.path())?;
    if is_cancelled() {
        return Err(MynxError::cancelled());
    }
    temp.persist(output)
        .map_err(|error| MynxError::io(format!("保存 RDML 文件失败：{}", error.error)))?;
    Ok(())
}
