//! Bio-Rad CFX `.pcrd` plate-setup writer.
//!
//! The writer changes only the plate setup in the selected output file. The
//! instrument's recorded run data, analysis parameters, and other metadata
//! remain intact. Saving over the source is atomic; files protected by a
//! Security Edition account key are rejected.

use flate2::{write::DeflateEncoder, Compression};
use mynx_contracts::{
    qpcr_run::{PlateFormat, RunDocument, TaskType, WellAssignment},
    task::MynxError,
};
use rawzip::{zipcrypto::Encryptor, CompressionMethod, ZipArchiveWriter};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;
use xmltree::{Element, EmitterConfig, XMLNode};
use zip::ZipArchive;

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_XML_BYTES: u64 = 256 * 1024 * 1024;
const CFX_STANDARD_PASSWORD: &[u8] = b"SecureCompressDecompressKeyiQ5V4Files!!##$$";

/// Writes an official-software-readable `.pcrd` with the current Mynx
/// assignments. The selected output may be the source file itself.
pub fn export_cfx_pcrd(document: &RunDocument, output: &Path) -> Result<(), MynxError> {
    export_cfx_pcrd_with_cancel(document, output, || false)
}

pub fn export_cfx_pcrd_with_cancel(
    document: &RunDocument,
    output: &Path,
    is_cancelled: impl Fn() -> bool,
) -> Result<(), MynxError> {
    if is_cancelled() {
        return Err(MynxError::cancelled());
    }
    if !document
        .metadata
        .source_file
        .to_ascii_lowercase()
        .ends_with(".pcrd")
    {
        return Err(MynxError::validation(
            "只能把从 Bio-Rad .pcrd 导入的运行另存为 CFX 原生文件。",
        ));
    }
    if !output
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pcrd"))
    {
        return Err(MynxError::validation("输出文件扩展名必须为 .pcrd。"));
    }
    let source = Path::new(&document.metadata.source_file);
    let source_metadata =
        std::fs::metadata(source).map_err(|error| MynxError::io(error.to_string()))?;
    if source_metadata.len() > MAX_FILE_BYTES {
        return Err(MynxError::validation("PCRD 文件超过 128 MiB 的读取限制。"));
    }
    let (entry_name, encrypted, mut xml_bytes) = read_pcrd_payload(source)?;
    let mut root = Element::parse(xml_bytes.as_slice())
        .map_err(|error| MynxError::validation(format!("无法解析 CFX PCRD XML：{error}")))?;
    if root.name != "experimentalData2" {
        return Err(MynxError::validation(
            "此 .pcrd 不是 Mynx 支持的 Bio-Rad CFX 实验文件。",
        ));
    }
    reject_regulated_file(&root)?;
    patch_plate_setup(&mut root, document)?;
    if is_cancelled() {
        return Err(MynxError::cancelled());
    }

    xml_bytes.clear();
    root.write_with_config(
        &mut xml_bytes,
        EmitterConfig::new()
            .write_document_declaration(true)
            .perform_indent(false),
    )
    .map_err(|error| MynxError::validation(format!("无法生成 CFX XML：{error}")))?;
    if xml_bytes.len() as u64 > MAX_XML_BYTES {
        return Err(MynxError::validation("生成的 CFX 文件超过安全大小限制。"));
    }

    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp = NamedTempFile::new_in(parent).map_err(|error| MynxError::io(error.to_string()))?;
    write_pcrd_archive(temp.as_file(), &entry_name, &xml_bytes, encrypted)?;
    temp.as_file()
        .sync_all()
        .map_err(|error| MynxError::io(error.to_string()))?;

    // Check the completed archive before making the output visible to the user.
    let (written_name, written_encrypted, written_xml) = read_pcrd_payload(temp.path())?;
    if written_name != entry_name || written_encrypted != encrypted {
        return Err(MynxError::validation(
            "生成后的 PCRD 容器结构校验失败，未保存输出文件。",
        ));
    }
    let written_root = Element::parse(written_xml.as_slice())
        .map_err(|error| MynxError::validation(format!("PCRD 回读校验失败：{error}")))?;
    validate_roundtrip(&root, &written_root, document)?;
    if is_cancelled() {
        return Err(MynxError::cancelled());
    }

    // The file dialog lets the user save over the source to keep the native
    // run document in sync. Persisting the verified temp file is atomic on the
    // same volume; a failed write leaves the original run untouched.
    temp.persist(output)
        .map_err(|error| MynxError::io(format!("保存 PCRD 文件失败：{}", error.error)))?;
    Ok(())
}

fn read_pcrd_payload(path: &Path) -> Result<(String, bool, Vec<u8>), MynxError> {
    let file = File::open(path).map_err(|error| MynxError::io(error.to_string()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|error| MynxError::validation(format!("不是可识别的 CFX PCRD 文件：{error}")))?;
    if archive.len() != 1 {
        return Err(MynxError::validation(
            "CFX PCRD 容器应包含一个实验数据条目；该文件变体暂不支持。",
        ));
    }
    let raw = archive
        .by_index_raw(0)
        .map_err(|error| MynxError::validation(error.to_string()))?;
    let name = raw.name().to_string();
    let encrypted = raw.encrypted();
    let uncompressed_size = raw.size();
    drop(raw);
    if uncompressed_size > MAX_XML_BYTES {
        return Err(MynxError::validation("CFX PCRD 解压后超过安全大小限制。"));
    }
    let entry = if encrypted {
        archive.by_index_decrypt(0, CFX_STANDARD_PASSWORD).map_err(|_| {
            MynxError::validation(
                "无法读取此加密 PCRD。当前支持标准 CFX 文件；Security Edition 文件需要厂商授权密钥。",
            )
        })?
    } else {
        archive
            .by_index(0)
            .map_err(|error| MynxError::validation(error.to_string()))?
    };
    let mut data = Vec::with_capacity(uncompressed_size as usize);
    entry
        .take(MAX_XML_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|error| MynxError::validation(format!("读取 PCRD 内容失败：{error}")))?;
    if data.len() as u64 > MAX_XML_BYTES {
        return Err(MynxError::validation("CFX PCRD 解压后超过安全大小限制。"));
    }
    Ok((name, encrypted, data))
}

fn reject_regulated_file(root: &Element) -> Result<(), MynxError> {
    let header = child(root, "header");
    let is_true = |name: &str| {
        header
            .and_then(|element| element.attributes.get(name))
            .is_some_and(|value| value.eq_ignore_ascii_case("true"))
    };
    if is_true("createdRegulatory")
        || is_true("modifiedRegulatory")
        || header.is_some_and(|element| {
            ["protectFileEditPassword", "protectFileOpenPassword"]
                .iter()
                .any(|key| {
                    element
                        .attributes
                        .get(*key)
                        .is_some_and(|value| !value.is_empty())
                })
        })
    {
        return Err(MynxError::validation(
            "受监管或受密码保护的 CFX 文件不能由 Mynx 改写。",
        ));
    }
    Ok(())
}

fn patch_plate_setup(root: &mut Element, document: &RunDocument) -> Result<(), MynxError> {
    if document.wells.len() != document.plate.well_count() {
        return Err(MynxError::validation(
            "运行孔数与板型不匹配，无法写入 CFX 文件。",
        ));
    }
    let plate = root
        .get_mut_child("plateSetup2")
        .ok_or_else(|| MynxError::validation("CFX 文件缺少 plateSetup2。"))?;
    let rows = document.plate.rows().to_string();
    let columns = document.plate.columns().to_string();
    if plate.attributes.get("rows") != Some(&rows)
        || plate.attributes.get("columns") != Some(&columns)
    {
        return Err(MynxError::validation(
            "Mynx 板型与原始 PCRD 不一致。请恢复原板型后再导出。",
        ));
    }
    let layer_list = plate
        .get_child("dyeLayersList")
        .ok_or_else(|| MynxError::validation("CFX 文件缺少 dyeLayersList。"))?;
    if !layer_list.children.iter().any(|node| {
        node.as_element()
            .is_some_and(|element| element.name == "dyeLayer")
    }) {
        return Err(MynxError::validation("CFX 文件没有可编辑的染料通道。"));
    }

    let mut targets = BTreeMap::<String, bool>::new();
    let mut samples = BTreeSet::<String>::new();
    let mut control_groups = BTreeMap::<String, bool>::new();
    for assignment in document.assignments.wells.values() {
        for target in assignment_targets(assignment) {
            if !target.is_empty() {
                targets
                    .entry(target.to_string())
                    .and_modify(|is_reference| *is_reference |= assignment.is_reference_gene)
                    .or_insert(assignment.is_reference_gene);
            }
        }
        let sample = sample_for_cfx(assignment);
        if !sample.is_empty() {
            samples.insert(sample.clone());
        }
        let group = if assignment.biological_group.is_empty() {
            sample
        } else {
            assignment.biological_group.clone()
        };
        if !group.is_empty() {
            control_groups
                .entry(group)
                .and_modify(|is_control| *is_control |= assignment.is_calibrator_sample)
                .or_insert(assignment.is_calibrator_sample);
        }
    }
    sync_name_list(plate, "geneNameList", "geneName", "shortName", &targets);
    sync_condition_name_list(plate, &samples, &control_groups);

    let layer_list = plate
        .get_mut_child("dyeLayersList")
        .ok_or_else(|| MynxError::validation("CFX 文件缺少 dyeLayersList。"))?;
    for layer in layer_list
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|element| element.name == "dyeLayer")
    {
        let fluor = layer
            .get_child("fluor")
            .and_then(|fluor| fluor.attributes.get("fluorName"))
            .cloned()
            .unwrap_or_default();
        let wells = layer
            .get_mut_child("wellSamples")
            .ok_or_else(|| MynxError::validation("CFX 染料通道缺少 wellSamples。"))?;
        let indices = wells
            .children
            .iter_mut()
            .filter_map(XMLNode::as_mut_element)
            .filter(|element| element.name == "wellSample")
            .filter_map(|element| {
                element
                    .attributes
                    .get("plateIndex")
                    .and_then(|value| value.parse::<usize>().ok())
                    .map(|index| (index, element))
            })
            .map(|(index, _)| index)
            .collect::<BTreeSet<_>>();
        if !(0..document.plate.well_count()).all(|index| indices.contains(&index)) {
            return Err(MynxError::validation(
                "CFX 染料通道的孔位索引不完整，不能安全写回。",
            ));
        }
        for index in 0..document.plate.well_count() {
            for well in wells
                .children
                .iter_mut()
                .filter_map(XMLNode::as_mut_element)
                .filter(|element| {
                    element.name == "wellSample"
                        && element
                            .attributes
                            .get("plateIndex")
                            .and_then(|value| value.parse::<usize>().ok())
                            == Some(index)
                })
            {
                let Some(assignment) = document
                    .assignments
                    .wells
                    .get(&position_from_index(index, document.plate).label())
                else {
                    continue;
                };
                if assignment_is_empty(assignment) {
                    continue;
                }
                let target = target_for_channel(assignment, &fluor);
                let sample = sample_for_cfx(assignment);
                let prior_target = well.attributes.get("geneName").cloned().unwrap_or_default();
                let prior_sample = well
                    .attributes
                    .get("conditionName")
                    .cloned()
                    .unwrap_or_default();
                let content_changed =
                    prior_target != target || prior_sample != assignment.sample_name;
                set_attr(well, "geneName", target);
                set_attr(well, "conditionName", &sample);
                if !assignment.biological_group.is_empty() {
                    set_attr(well, "condition2Name", &assignment.biological_group);
                }
                set_attr(well, "wellSampleType", cfx_task_type(assignment.task_type));
                if content_changed || assignment.task_type != TaskType::Standard {
                    set_attr(well, "sampleQuantity", "NaN");
                }
            }
        }
    }

    sync_analysis_sets(plate, document)?;

    let excluded = document
        .assignments
        .wells
        .iter()
        .filter_map(|(label, assignment)| {
            assignment.excluded.then(|| {
                let position = mynx_contracts::qpcr_run::WellPosition::parse(label)?;
                Some(
                    position.row as usize * document.plate.columns() as usize
                        + position.column as usize,
                )
            })?
        })
        .collect::<BTreeSet<_>>();
    if excluded.is_empty() {
        plate.children.retain(|node| {
            node.as_element()
                .is_none_or(|element| element.name != "excludedWellsList")
        });
    } else {
        let list = ensure_child(plate, "excludedWellsList");
        set_attr(
            list,
            "excludedWellsIndexes",
            &excluded
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    Ok(())
}

fn sync_condition_name_list(
    plate: &mut Element,
    samples: &BTreeSet<String>,
    control_groups: &BTreeMap<String, bool>,
) {
    let list = ensure_child(plate, "conditionNameList");
    let mut found = BTreeSet::new();
    for item in list
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|element| element.name == "conditionName")
    {
        let name = item
            .attributes
            .get("shortName")
            .cloned()
            .unwrap_or_default();
        if !name.is_empty() {
            found.insert(name.clone());
        }
        if let Some(is_control) = control_groups.get(&name) {
            set_attr(item, "isControlReference", bool_word(*is_control));
        }
    }

    let template = list
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .find(|element| element.name == "conditionName")
        .cloned();
    for name in samples.iter().chain(control_groups.keys()) {
        if found.contains(name) {
            continue;
        }
        let mut item = template
            .clone()
            .unwrap_or_else(|| default_name_entry("conditionName", name, false));
        set_attr(&mut item, "shortName", name);
        set_attr(&mut item, "fullName", name);
        set_attr(
            &mut item,
            "isControlReference",
            bool_word(control_groups.get(name).copied().unwrap_or(false)),
        );
        list.children.push(XMLNode::Element(item));
        found.insert(name.clone());
    }
}

fn sync_analysis_sets(plate: &mut Element, document: &RunDocument) -> Result<(), MynxError> {
    let Some(layers) = child(plate, "dyeLayersList") else {
        return Ok(());
    };
    let mut members = BTreeMap::<String, BTreeSet<usize>>::new();
    for layer in layers
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .filter(|element| element.name == "dyeLayer")
    {
        let Some(wells) = child(layer, "wellSamples") else {
            continue;
        };
        for well in wells
            .children
            .iter()
            .filter_map(XMLNode::as_element)
            .filter(|element| element.name == "wellSample")
        {
            let Some(index) = well
                .attributes
                .get("plateIndex")
                .and_then(|value| value.parse::<usize>().ok())
            else {
                continue;
            };
            if index >= document.plate.well_count()
                || well
                    .attributes
                    .get("wellSampleType")
                    .is_some_and(|value| value == "wcEmpty")
            {
                continue;
            }
            if let Some(target) = well
                .attributes
                .get("geneName")
                .filter(|target| !target.is_empty())
            {
                members.entry(target.clone()).or_default().insert(index);
            }
        }
    }

    let known_targets = child(plate, "geneNameList")
        .into_iter()
        .flat_map(|list| list.children.iter().filter_map(XMLNode::as_element))
        .filter(|item| item.name == "geneName")
        .filter_map(|item| item.attributes.get("shortName").cloned())
        .collect::<BTreeSet<_>>();
    let Some(sets) = plate.get_mut_child("analysisSets") else {
        return Ok(());
    };
    let template = sets
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .find(|group| {
            group.name == "wellGroup"
                && group
                    .attributes
                    .get("wellSetType")
                    .is_some_and(|kind| kind == "wstAnalysisSet")
        })
        .cloned();
    let mut existing = BTreeSet::new();
    for group in sets
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|group| {
            group.name == "wellGroup"
                && group
                    .attributes
                    .get("wellSetType")
                    .is_some_and(|kind| kind == "wstAnalysisSet")
        })
    {
        let name = group
            .attributes
            .get("wellGroupName")
            .cloned()
            .unwrap_or_default();
        if known_targets.contains(&name) {
            let indices = members.get(&name).cloned().unwrap_or_default();
            set_attr(
                group,
                "wellGroupMembers",
                &indices
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            );
            existing.insert(name);
        }
    }

    for (name, indices) in &members {
        if existing.contains(name) {
            continue;
        }
        let mut group = template.clone().unwrap_or_else(|| {
            let mut group = Element::new("wellGroup");
            set_attr(&mut group, "wellSetType", "wstAnalysisSet");
            set_attr(&mut group, "rows", &document.plate.rows().to_string());
            set_attr(&mut group, "columns", &document.plate.columns().to_string());
            group
        });
        set_attr(&mut group, "wellGroupName", name);
        set_attr(&mut group, "rows", &document.plate.rows().to_string());
        set_attr(&mut group, "columns", &document.plate.columns().to_string());
        set_attr(
            &mut group,
            "wellGroupMembers",
            &indices
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        set_attr(&mut group, "gUI", &new_guid()?);
        sets.children.push(XMLNode::Element(group));
    }
    Ok(())
}

fn new_guid() -> Result<String, MynxError> {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|error| MynxError::io(error.to_string()))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}

fn sync_name_list(
    plate: &mut Element,
    list_name: &str,
    item_name: &str,
    key_name: &str,
    desired: &BTreeMap<String, bool>,
) {
    let list = ensure_child(plate, list_name);
    let mut found = BTreeSet::new();
    for item in list
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .filter(|element| element.name == item_name)
    {
        let key = item.attributes.get(key_name).cloned().unwrap_or_default();
        let control = desired.get(&key).copied().unwrap_or(false);
        if !key.is_empty() {
            found.insert(key.clone());
        }
        set_attr(item, "isControlReference", bool_word(control));
    }
    let template = list
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .find(|element| element.name == item_name)
        .cloned();
    for (name, is_control) in desired {
        if found.contains(name) {
            continue;
        }
        let mut item = template
            .clone()
            .unwrap_or_else(|| default_name_entry(item_name, name, *is_control));
        set_attr(&mut item, key_name, name);
        set_attr(&mut item, "fullName", name);
        set_attr(&mut item, "isControlReference", bool_word(*is_control));
        if list_name == "geneNameList" {
            // A new target must not inherit a different assay's measured efficiency.
            item.attributes.remove("efficiency");
        }
        list.children.push(XMLNode::Element(item));
    }
}

fn default_name_entry(name: &str, value: &str, is_control: bool) -> Element {
    let mut element = Element::new(name);
    element.attributes.insert("shortName".into(), value.into());
    element.attributes.insert("fullName".into(), value.into());
    element
        .attributes
        .insert("geneColor".into(), "-16744448".into());
    element
        .attributes
        .insert("isControlReference".into(), bool_word(is_control).into());
    element
        .attributes
        .insert("showGeneInGraph".into(), "true".into());
    element
        .attributes
        .insert("autoEfficiencyCheck".into(), "true".into());
    element
}

fn target_for_channel<'a>(assignment: &'a WellAssignment, channel: &str) -> &'a str {
    assignment
        .channel_targets
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(channel))
        .map(|(_, target)| target.as_str())
        .or_else(|| {
            (assignment.channel_targets.len() == 1)
                .then(|| {
                    assignment
                        .channel_targets
                        .values()
                        .next()
                        .map(String::as_str)
                })
                .flatten()
        })
        .unwrap_or(&assignment.target_name)
}

fn assignment_targets(assignment: &WellAssignment) -> BTreeSet<String> {
    if assignment.channel_targets.is_empty() {
        BTreeSet::from([assignment.target_name.clone()])
    } else {
        assignment.channel_targets.values().cloned().collect()
    }
}

fn sample_for_cfx(assignment: &WellAssignment) -> String {
    if assignment.task_type == TaskType::Ntc && assignment.sample_name.is_empty() {
        "NTC".into()
    } else {
        assignment.sample_name.clone()
    }
}

fn assignment_is_empty(assignment: &WellAssignment) -> bool {
    assignment.sample_name.is_empty()
        && assignment.target_name.is_empty()
        && assignment.biological_group.is_empty()
        && assignment.channel_targets.is_empty()
        && assignment.task_type == TaskType::Unknown
        && !assignment.is_reference_gene
        && !assignment.is_calibrator_sample
}

fn cfx_task_type(task: TaskType) -> &'static str {
    match task {
        TaskType::Unknown => "wcSample",
        TaskType::Standard => "wcStandard",
        TaskType::Ntc => "wcNTC",
        TaskType::Positive => "wcPostiveControl",
    }
}

fn bool_word(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

fn position_from_index(index: usize, plate: PlateFormat) -> mynx_contracts::qpcr_run::WellPosition {
    let columns = plate.columns() as usize;
    mynx_contracts::qpcr_run::WellPosition::new((index / columns) as u8, (index % columns) as u8)
        .expect("validated plate index")
}

fn ensure_child<'a>(parent: &'a mut Element, name: &str) -> &'a mut Element {
    let index = parent.children.iter().position(|node| {
        node.as_element()
            .is_some_and(|element| element.name == name)
    });
    if let Some(index) = index {
        return parent.children[index]
            .as_mut_element()
            .expect("element node");
    }
    parent.children.push(XMLNode::Element(Element::new(name)));
    parent
        .children
        .last_mut()
        .unwrap()
        .as_mut_element()
        .unwrap()
}

fn child<'a>(parent: &'a Element, name: &str) -> Option<&'a Element> {
    parent
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .find(|element| element.name == name)
}

fn set_attr(element: &mut Element, name: &str, value: &str) {
    element
        .attributes
        .insert(name.to_string(), value.to_string());
}

fn write_pcrd_archive(
    output: &File,
    entry_name: &str,
    xml: &[u8],
    encrypted: bool,
) -> Result<(), MynxError> {
    let mut archive = ZipArchiveWriter::new(output);
    let (mut entry, config) = archive
        .new_file(entry_name)
        .compression_method(CompressionMethod::DEFLATE)
        .encrypted(encrypted)
        .start()
        .map_err(|error| MynxError::io(error.to_string()))?;

    let descriptor = if encrypted {
        let mut header_random = [0_u8; 11];
        getrandom::getrandom(&mut header_random)
            .map_err(|error| MynxError::io(error.to_string()))?;
        let check_byte = (entry.last_modified_dos().packed_time() >> 8) as u8;
        let encryptor =
            Encryptor::new(&mut entry, CFX_STANDARD_PASSWORD, header_random, check_byte)
                .map_err(|error| MynxError::io(error.to_string()))?;
        let deflater = DeflateEncoder::new(encryptor, Compression::default());
        let mut writer = config.wrap(deflater);
        writer
            .write_all(xml)
            .map_err(|error| MynxError::io(error.to_string()))?;
        let (deflater, descriptor) = writer
            .finish()
            .map_err(|error| MynxError::io(error.to_string()))?;
        deflater
            .finish()
            .map_err(|error| MynxError::io(error.to_string()))?;
        descriptor
    } else {
        let mut writer = config.wrap(&mut entry);
        writer
            .write_all(xml)
            .map_err(|error| MynxError::io(error.to_string()))?;
        let (_entry, descriptor) = writer
            .finish()
            .map_err(|error| MynxError::io(error.to_string()))?;
        descriptor
    };

    entry
        .finish(descriptor)
        .map_err(|error| MynxError::io(error.to_string()))?;
    archive
        .finish()
        .map_err(|error| MynxError::io(error.to_string()))?;
    Ok(())
}

fn validate_roundtrip(
    before: &Element,
    after: &Element,
    document: &RunDocument,
) -> Result<(), MynxError> {
    let before_run = child(before, "runData");
    let after_run = child(after, "runData");
    if before_run != after_run {
        return Err(MynxError::validation(
            "PCRD 回读校验发现原始 runData 发生变化，未保存输出文件。",
        ));
    }
    let plate = child(after, "plateSetup2")
        .ok_or_else(|| MynxError::validation("PCRD 回读校验缺少 plateSetup2。"))?;
    let actual_excluded = child(plate, "excludedWellsList")
        .and_then(|list| list.attributes.get("excludedWellsIndexes"))
        .map(|indices| {
            indices
                .split(',')
                .filter_map(|value| value.parse::<usize>().ok())
                .collect::<BTreeSet<_>>()
        })
        .unwrap_or_default();
    let expected_excluded = document
        .assignments
        .wells
        .iter()
        .filter_map(|(label, assignment)| {
            let position = mynx_contracts::qpcr_run::WellPosition::parse(label)?;
            assignment.excluded.then_some(
                position.row as usize * document.plate.columns() as usize
                    + position.column as usize,
            )
        })
        .collect::<BTreeSet<_>>();
    if actual_excluded != expected_excluded {
        return Err(MynxError::validation(
            "PCRD 回读校验发现排除孔与编辑结果不一致。",
        ));
    }
    let layers = child(plate, "dyeLayersList")
        .ok_or_else(|| MynxError::validation("PCRD 回读校验缺少 dyeLayersList。"))?;
    for layer in layers
        .children
        .iter()
        .filter_map(XMLNode::as_element)
        .filter(|element| element.name == "dyeLayer")
    {
        let channel = child(layer, "fluor")
            .and_then(|fluor| fluor.attributes.get("fluorName"))
            .map(String::as_str)
            .unwrap_or_default();
        let wells = child(layer, "wellSamples")
            .ok_or_else(|| MynxError::validation("PCRD 回读校验缺少 wellSamples。"))?;
        for sample in wells
            .children
            .iter()
            .filter_map(XMLNode::as_element)
            .filter(|element| element.name == "wellSample")
        {
            let Some(index) = sample
                .attributes
                .get("plateIndex")
                .and_then(|value| value.parse::<usize>().ok())
            else {
                continue;
            };
            let Some(position) = (index < document.plate.well_count())
                .then(|| position_from_index(index, document.plate))
            else {
                continue;
            };
            let Some(assignment) = document.assignments.wells.get(&position.label()) else {
                continue;
            };
            if assignment_is_empty(assignment) {
                continue;
            }
            let expected_target = target_for_channel(assignment, channel);
            let expected_sample = sample_for_cfx(assignment);
            let target = sample
                .attributes
                .get("geneName")
                .map(String::as_str)
                .unwrap_or_default();
            let sample_name = sample
                .attributes
                .get("conditionName")
                .map(String::as_str)
                .unwrap_or_default();
            let task = sample
                .attributes
                .get("wellSampleType")
                .map(String::as_str)
                .unwrap_or_default();
            let biological_group = sample
                .attributes
                .get("condition2Name")
                .map(String::as_str)
                .unwrap_or_default();
            if target != expected_target
                || sample_name != expected_sample
                || (!assignment.biological_group.is_empty()
                    && biological_group != assignment.biological_group)
                || task != cfx_task_type(assignment.task_type)
            {
                return Err(MynxError::validation(format!(
                    "PCRD 回读校验发现 {} 的样本、靶标或角色与 Mynx 编辑不一致。",
                    position.label()
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run_document::blank_document;
    use mynx_contracts::qpcr_run::PlateFormat;

    fn fixture_xml() -> Vec<u8> {
        let wells = (0..96)
            .map(|index| {
                format!(
                    "<wellSample plateIndex=\"{index}\" replicateNumber=\"17\" wellSampleType=\"wcEmpty\" geneName=\"\" conditionName=\"\" condition2Name=\"\" sampleQuantity=\"NaN\"/>"
                )
            })
            .collect::<String>();
        format!(
            "<experimentalData2><header createdRegulatory=\"False\" modifiedRegulatory=\"False\" protectFileEditPassword=\"\" protectFileOpenPassword=\"\"/><plateSetup2 rows=\"8\" columns=\"12\"><geneNameList><geneName shortName=\"Old target\" isControlReference=\"false\"/></geneNameList><conditionNameList/><analysisSets><wellGroup wellGroupName=\"Old target\" gUI=\"f05f3423-5f8f-46b8-ba08-6bcf52f20f2a\" rows=\"8\" columns=\"12\" wellSetType=\"wstAnalysisSet\" wellGroupMembers=\"0,1\"/></analysisSets><dyeLayersList><dyeLayer><fluor fluorName=\"FAM\" channelPosition=\"0\"/><wellSamples>{wells}</wellSamples></dyeLayer></dyeLayersList></plateSetup2><runData><source>raw fluorescence stays intact</source></runData></experimentalData2>"
        )
        .into_bytes()
    }

    fn cfx_document(source: &Path) -> RunDocument {
        let mut document =
            blank_document(PlateFormat::Wells96, source.to_string_lossy().into_owned());
        let assignment = document.assignments.wells.get_mut("A01").unwrap();
        assignment.sample_name = "Sample 1".into();
        assignment.target_name = "GAPDH".into();
        assignment.biological_group = "Control 1".into();
        assignment.is_calibrator_sample = true;
        assignment
            .channel_targets
            .insert("FAM".into(), "GAPDH".into());
        document.assignments.wells.get_mut("A02").unwrap().excluded = true;
        document
    }

    fn encrypted_fixture(path: &Path) {
        let file = File::create(path).unwrap();
        write_pcrd_archive(&file, "run.pcrd", &fixture_xml(), true).unwrap();
        file.sync_all().unwrap();
    }

    #[test]
    fn saves_cfx_plate_edits_over_source_and_preserves_run_data() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("run.pcrd");
        encrypted_fixture(&path);
        let original = read_pcrd_payload(&path).unwrap().2;
        let original_root = Element::parse(original.as_slice()).unwrap();
        let document = cfx_document(&path);

        export_cfx_pcrd(&document, &path).unwrap();

        let (entry_name, encrypted, rewritten) = read_pcrd_payload(&path).unwrap();
        assert_eq!(entry_name, "run.pcrd");
        assert!(encrypted);
        let rewritten_root = Element::parse(rewritten.as_slice()).unwrap();
        assert_eq!(
            child(&original_root, "runData"),
            child(&rewritten_root, "runData")
        );
        let plate = child(&rewritten_root, "plateSetup2").unwrap();
        let first_well = plate
            .children
            .iter()
            .filter_map(XMLNode::as_element)
            .find(|element| element.name == "dyeLayersList")
            .and_then(|layers| {
                layers
                    .children
                    .iter()
                    .filter_map(XMLNode::as_element)
                    .find(|element| element.name == "dyeLayer")
            })
            .and_then(|layer| child(layer, "wellSamples"))
            .and_then(|wells| {
                wells
                    .children
                    .iter()
                    .filter_map(XMLNode::as_element)
                    .find(|well| {
                        well.attributes
                            .get("plateIndex")
                            .is_some_and(|value| value == "0")
                    })
            })
            .unwrap();
        assert_eq!(first_well.attributes.get("geneName").unwrap(), "GAPDH");
        assert_eq!(
            first_well.attributes.get("condition2Name").unwrap(),
            "Control 1"
        );
        assert_eq!(first_well.attributes.get("replicateNumber").unwrap(), "17");
        let analysis_sets = child(plate, "analysisSets").unwrap();
        let new_target_group = analysis_sets
            .children
            .iter()
            .filter_map(XMLNode::as_element)
            .find(|group| {
                group
                    .attributes
                    .get("wellGroupName")
                    .is_some_and(|name| name == "GAPDH")
            })
            .unwrap();
        assert_eq!(
            new_target_group.attributes.get("wellGroupMembers").unwrap(),
            "0"
        );
        let old_target_group = analysis_sets
            .children
            .iter()
            .filter_map(XMLNode::as_element)
            .find(|group| {
                group
                    .attributes
                    .get("wellGroupName")
                    .is_some_and(|name| name == "Old target")
            })
            .unwrap();
        assert_eq!(
            old_target_group.attributes.get("wellGroupMembers").unwrap(),
            ""
        );
        let controls = child(plate, "conditionNameList").unwrap();
        let control = controls
            .children
            .iter()
            .filter_map(XMLNode::as_element)
            .find(|item| {
                item.attributes
                    .get("shortName")
                    .is_some_and(|name| name == "Control 1")
            })
            .unwrap();
        assert_eq!(
            control.attributes.get("isControlReference").unwrap(),
            "true"
        );
        assert_eq!(
            first_well.attributes.get("conditionName").unwrap(),
            "Sample 1"
        );
        assert_eq!(
            first_well.attributes.get("wellSampleType").unwrap(),
            "wcSample"
        );
        assert_eq!(
            child(plate, "excludedWellsList")
                .unwrap()
                .attributes
                .get("excludedWellsIndexes")
                .unwrap(),
            "1"
        );
    }

    #[test]
    fn cancelled_export_does_not_change_the_source_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("run.pcrd");
        encrypted_fixture(&path);
        let before = std::fs::read(&path).unwrap();
        let document = cfx_document(&path);

        let error = export_cfx_pcrd_with_cancel(&document, &path, || true).unwrap_err();

        assert_eq!(error.code, mynx_contracts::task::ErrorCode::Cancelled);
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
}
