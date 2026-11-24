//! Adapter for readable XML exports and unencrypted Bio-Rad containers.

use super::{finite, parse_task};
use crate::{
    curve::analyze_melt_curve,
    run_document::{blank_document, well_index},
};
use mynx_contracts::{
    qpcr_run::{AmplificationPoint, PlateFormat, RunDocument, TaskType, WellPosition},
    task::MynxError,
};
use roxmltree::{Document, Node};
use std::{
    fs::File,
    io::{Cursor, Read, Seek},
};
use zip::ZipArchive;

const MAX_BYTES: u64 = 128 * 1024 * 1024;
const FALLBACK: &str = "请在仪器软件中导出 RDML（保留曲线）或 CSV/Excel 结果表。";

pub fn parse_pcrd(path: &str) -> Result<RunDocument, MynxError> {
    super::cfx_pcrd::parse_pcrd(path)
}

pub(super) fn parse_xml_export(path: &str, instrument: &str) -> Result<RunDocument, MynxError> {
    let file = File::open(path).map_err(|error| MynxError::io(error.to_string()))?;
    let mut remaining = MAX_BYTES;
    let payloads = if let Ok(archive) = ZipArchive::new(&file) {
        xml_members(archive, &mut remaining, false)?
    } else {
        if file
            .metadata()
            .map_err(|error| MynxError::io(error.to_string()))?
            .len()
            > MAX_BYTES
        {
            return Err(MynxError::validation("qPCR 文件超出导入大小限制。"));
        }
        vec![read_limited(
            File::open(path).map_err(|error| MynxError::io(error.to_string()))?,
            &mut remaining,
        )?]
    };

    let texts = payloads
        .iter()
        .filter_map(|bytes| xml_text(bytes))
        .collect::<Vec<_>>();
    let xml = texts
        .iter()
        .filter_map(|text| {
            Document::parse_with_options(
                text,
                roxmltree::ParsingOptions {
                    nodes_limit: 2_000_000,
                    ..roxmltree::ParsingOptions::default()
                },
            )
            .ok()
        })
        .collect::<Vec<_>>();
    let wells = xml
        .iter()
        .flat_map(|doc| {
            doc.descendants().filter(|node| {
                tag(*node, &["well", "wellresult", "welldata", "reaction"])
                    && attribute(*node, &["well", "position", "id", "name", "row"]).is_some()
            })
        })
        .collect::<Vec<_>>();

    let plate = xml
        .iter()
        .find_map(|doc| doc.descendants().find_map(declared_plate))
        .unwrap_or_else(|| {
            if wells.iter().any(|well| {
                position_id(*well).is_some_and(|id| {
                    WellPosition::parse(id)
                        .is_some_and(|pos| well_index(PlateFormat::Wells96, pos).is_none())
                        || id.parse::<u16>().is_ok_and(|index| index > 96)
                })
            }) {
                PlateFormat::Wells384
            } else {
                PlateFormat::Wells96
            }
        });
    let mut document = blank_document(plate, path.into());
    document.metadata.instrument = Some(instrument.into());
    let mut count = 0;
    for node in wells {
        let Some(position) = position(node, plate) else {
            document
                .metadata
                .warnings
                .push("Skipped a record without a valid well coordinate.".into());
            continue;
        };
        let Some(index) = well_index(plate, position) else {
            return Err(MynxError::validation(format!(
                "{} is outside the declared plate.",
                position.label()
            )));
        };
        let well = &mut document.wells[index];
        let assignment = document
            .assignments
            .wells
            .get_mut(&position.label())
            .unwrap();
        if let Some(sample) = field(node, &["sample", "samplename", "sampleid"]) {
            assignment.sample_name = sample.to_string();
        }
        if let Some(task) = field(node, &["task", "role", "tasktype"]) {
            assignment.task_type = parse_task(task);
        } else if assignment.task_type == TaskType::Unknown
            && assignment.sample_name.eq_ignore_ascii_case("NTC")
        {
            assignment.task_type = TaskType::Ntc;
        }
        let nested = node
            .children()
            .filter(|child| {
                tag(*child, &["channel", "assay", "detector", "data"])
                    && child.children().any(|n| n.is_element())
            })
            .collect::<Vec<_>>();
        for signal in if nested.is_empty() {
            vec![node]
        } else {
            nested
        } {
            let target = field(signal, &["target", "targetname", "assay"])
                .or_else(|| field(node, &["target", "targetname", "assay"]))
                .unwrap_or_default();
            let channel = field(signal, &["channel", "dye", "fluor", "reporter"])
                .or_else(|| {
                    (signal != node)
                        .then(|| attribute(signal, &["name", "id"]))
                        .flatten()
                })
                .or_else(|| field(node, &["channel", "dye", "fluor", "reporter"]))
                .unwrap_or("default");
            let cq = field(signal, &["cq", "ct", "cqvalue", "ctvalue"]);
            let amp = points(
                signal,
                &["amplification", "amplificationdata", "amplificationcurve"],
                &["cycle", "cyc"],
            );
            let melt = points(
                signal,
                &["melt", "meltcurve", "meltingcurve", "meltdata"],
                &["temperature", "temp", "tempc", "tmp"],
            );
            if cq.is_none()
                && amp.is_empty()
                && melt.is_empty()
                && target.is_empty()
                && assignment.sample_name.is_empty()
            {
                continue;
            }
            count += 1;
            let value = well.cq_channels.entry(channel.into()).or_insert(None);
            if let Some(cq) = cq.and_then(finite) {
                *value = Some(cq);
            }
            if !target.is_empty() {
                if assignment.target_name.is_empty() {
                    assignment.target_name = target.into();
                }
                assignment
                    .channel_targets
                    .insert(channel.into(), target.into());
            }
            let trace = well.traces.entry(channel.into()).or_default();
            trace.amplification.extend(
                amp.into_iter()
                    .map(|(cycle, rfu)| AmplificationPoint { cycle, rfu }),
            );
            let melt = trace
                .melt_curve
                .iter()
                .map(|point| (point.temp_c, point.rfu))
                .chain(melt)
                .collect::<Vec<_>>();
            (trace.melt_curve, trace.melt_peaks) = analyze_melt_curve(&melt, 0.0);
        }
    }
    if count == 0 {
        return Err(MynxError::validation(format!(
            "未识别到 {instrument} 孔位记录。{FALLBACK}"
        )));
    }
    Ok(document)
}

fn xml_members<R: Read + Seek>(
    mut zip: ZipArchive<R>,
    remaining: &mut u64,
    nested: bool,
) -> Result<Vec<Vec<u8>>, MynxError> {
    if zip.len() > 4096 {
        return Err(MynxError::validation(format!(
            "qPCR 压缩包中条目过多。{FALLBACK}"
        )));
    }
    let mut payloads = Vec::new();
    for index in 0..zip.len() {
        let raw = zip
            .by_index_raw(index)
            .map_err(|error| MynxError::validation(error.to_string()))?;
        let name = raw.name().to_ascii_lowercase();
        if !name.ends_with(".xml") && !name.ends_with(".pcrd") {
            continue;
        }
        if raw.encrypted() {
            return Err(MynxError::validation(format!(
                "此 PCRD 使用仪器软件的加密封装。{FALLBACK}"
            )));
        }
        if raw.size() > *remaining {
            return Err(MynxError::validation(format!(
                "qPCR 压缩包解压后超出大小限制。{FALLBACK}"
            )));
        }
        drop(raw);
        let entry = zip
            .by_index(index)
            .map_err(|error| MynxError::validation(format!("{error}。{FALLBACK}")))?;
        let data = read_limited(entry, remaining)?;
        if !nested && name.ends_with(".pcrd") {
            if let Ok(inner) = ZipArchive::new(Cursor::new(data.as_slice())) {
                payloads.extend(xml_members(inner, remaining, true)?);
                continue;
            }
        }
        payloads.push(data);
    }
    Ok(payloads)
}

fn read_limited(input: impl Read, remaining: &mut u64) -> Result<Vec<u8>, MynxError> {
    let mut bytes = Vec::new();
    input
        .take(*remaining + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| MynxError::io(error.to_string()))?;
    *remaining = remaining
        .checked_sub(bytes.len() as u64)
        .ok_or_else(|| MynxError::validation(format!("qPCR 数据超出大小限制。{FALLBACK}")))?;
    Ok(bytes)
}

fn xml_text(bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes
        .strip_prefix(&[0xff, 0xfe])
        .or_else(|| bytes.strip_prefix(&[0xfe, 0xff]))
    {
        let little = bytes[0] == 0xff;
        let words = rest
            .chunks_exact(2)
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect::<Vec<_>>();
        return String::from_utf16(&words).ok();
    }
    let text = std::str::from_utf8(bytes)
        .ok()?
        .trim_start_matches('\u{feff}');
    text.trim_start().starts_with('<').then(|| text.to_string())
}

fn tag(node: Node<'_, '_>, names: &[&str]) -> bool {
    node.is_element()
        && names
            .iter()
            .any(|name| node.tag_name().name().eq_ignore_ascii_case(name))
}

fn attribute<'a>(node: Node<'a, '_>, names: &[&str]) -> Option<&'a str> {
    node.attributes()
        .find(|attribute| {
            names
                .iter()
                .any(|name| attribute.name().eq_ignore_ascii_case(name))
        })
        .map(|attribute| attribute.value())
}

fn field<'a>(node: Node<'a, '_>, names: &[&str]) -> Option<&'a str> {
    attribute(node, names).or_else(|| {
        node.children()
            .find(|child| tag(*child, names))
            .and_then(|child| child.text())
    })
}

fn position_id<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    attribute(node, &["well", "position", "id", "name"])
}

fn position(node: Node<'_, '_>, plate: PlateFormat) -> Option<WellPosition> {
    if let Some(id) = position_id(node) {
        if let Some(position) = WellPosition::parse(id) {
            return Some(position);
        }
        if let Ok(number) = id.trim().parse::<u16>() {
            let offset = number.checked_sub(1)?;
            let cols = u16::from(plate.columns());
            return WellPosition::new(u8::try_from(offset / cols).ok()?, (offset % cols) as u8);
        }
    }
    let row = attribute(node, &["row"])?
        .parse::<u8>()
        .ok()?
        .checked_sub(1)?;
    let col = attribute(node, &["col", "column"])?
        .parse::<u8>()
        .ok()?
        .checked_sub(1)?;
    WellPosition::new(row, col)
}

fn declared_plate(node: Node<'_, '_>) -> Option<PlateFormat> {
    match attribute(node, &["plate", "wellcount", "plateformat"]) {
        Some("384") => Some(PlateFormat::Wells384),
        Some("96") => Some(PlateFormat::Wells96),
        _ => match (
            attribute(node, &["rows"]),
            attribute(node, &["columns", "cols"]),
        ) {
            (Some("16"), Some("24")) => Some(PlateFormat::Wells384),
            (Some("8"), Some("12")) => Some(PlateFormat::Wells96),
            _ => None,
        },
    }
}

fn points(node: Node<'_, '_>, containers: &[&str], axes: &[&str]) -> Vec<(f64, f64)> {
    let signals = &["rfu", "fluorescence", "value", "fluor", "y"];
    let mut points = Vec::new();
    for curve in node
        .descendants()
        .filter(|candidate| tag(*candidate, containers))
    {
        let mut x = None;
        for child in curve.children().filter(Node::is_element) {
            if let Some(point) = field(child, axes)
                .or_else(|| attribute(child, &["x"]))
                .and_then(finite)
                .zip(field(child, signals).and_then(finite))
            {
                points.push(point);
            } else if tag(child, axes) {
                x = child.text().and_then(finite);
            } else if tag(child, signals) {
                points.extend(x.take().zip(child.text().and_then(finite)));
            }
        }
    }
    points
}
