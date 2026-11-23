use crate::curve::analyze_melt_curve;
use crate::run_document::{blank_document, replace_well};
use mynx_contracts::qpcr_run::{PlateFormat, RunDocument, TaskType, WellPosition};
use mynx_contracts::task::MynxError;
use quick_xml::events::Event;
use quick_xml::Reader;
use quick_xml::XmlVersion;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

#[derive(Default)]
struct ParsedWell {
    position: Option<WellPosition>, sample: String, target: String, channel: String,
    cq: Option<f64>, amplification: Vec<(f64, f64)>, melt: Vec<(f64, f64)>,
    pending_x: Option<f64>, pending_rfu: Option<f64>, in_melt: bool,
}

pub fn parse_pcrd(path: &str) -> Result<RunDocument, MynxError> { parse_archive_instrument(path, "Bio-Rad") }
pub fn parse_eds(path: &str) -> Result<RunDocument, MynxError> { parse_archive_instrument(path, "Thermo/ABI") }
pub fn parse_rdml(path: &str) -> Result<RunDocument, MynxError> { let payloads = read_payloads(path)?; parse_payloads(path, "RDML", &payloads) }

fn parse_archive_instrument(path: &str, instrument: &str) -> Result<RunDocument, MynxError> {
    let payloads = read_payloads(path)?;
    let mut document = parse_payloads(path, instrument, &payloads)?;
    document.metadata.instrument = Some(instrument.to_string());
    Ok(document)
}

fn read_payloads(path: &str) -> Result<Vec<(String, Vec<u8>)>, MynxError> {
    let mut file = File::open(path).map_err(|error| MynxError::io(format!("无法读取文件 {}: {}", path, error)))?;
    let mut raw = Vec::new();
    file.read_to_end(&mut raw).map_err(|error| MynxError::io(error.to_string()))?;
    if let Ok(mut archive) = ZipArchive::new(std::io::Cursor::new(&raw)) {
        let mut entries = Vec::new();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|error| MynxError::io(error.to_string()))?;
            if !entry.name().to_ascii_lowercase().ends_with(".xml") { continue; }
            let name = entry.name().to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|error| MynxError::io(error.to_string()))?;
            entries.push((name, bytes));
        }
        if entries.is_empty() { return Err(MynxError::validation("压缩包内未找到 XML 原始数据。请导出表格后重试。")); }
        Ok(entries)
    } else if raw.iter().any(|byte| *byte == b'<') {
        Ok(vec![(Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or("run.xml").into(), raw)])
    } else {
        Err(MynxError::validation("文件不是可识别的 ZIP/XML 原始数据。请导出为 CSV 或 Excel 作为兜底。"))
    }
}

fn parse_payloads(path: &str, instrument: &str, payloads: &[(String, Vec<u8>)]) -> Result<RunDocument, MynxError> {
    let mut parsed = Vec::new();
    let mut detected_plate = None;
    let mut warnings = Vec::new();
    for (name, bytes) in payloads {
        if let Some(plate) = detect_plate(bytes) { detected_plate = Some(plate); }
        match parse_xml(name, bytes) { Ok(mut wells) => parsed.append(&mut wells), Err(error) => warnings.push(format!("{}: {}", name, error)) }
    }
    if parsed.is_empty() { return Err(MynxError::validation(format!("未在 {} 文件中识别到孔位数据。请导出结果表后使用手动列映射。", instrument))); }
    let plate = detected_plate.unwrap_or_else(|| infer_plate(&parsed));
    let mut document = blank_document(plate, path.to_string());
    document.metadata.instrument = Some(instrument.to_string());
    document.metadata.warnings = warnings;
    for item in parsed {
        let Some(position) = item.position else { continue; };
        let mut well = crate::run_document::empty_well(position);
        well.cq_channels.insert(if item.channel.is_empty() { "default".into() } else { item.channel.clone() }, item.cq);
        well.amplification = item.amplification.into_iter().map(|(cycle, rfu)| mynx_contracts::qpcr_run::AmplificationPoint { cycle, rfu }).collect();
        let (curve, peaks) = analyze_melt_curve(&item.melt, 0.0);
        well.melt_curve = curve;
        well.melt_peaks = peaks;
        replace_well(&mut document, well);
        if let Some(assignment) = document.assignments.wells.get_mut(&position.label()) { assignment.sample_name = item.sample; assignment.target_name = item.target; assignment.task_type = TaskType::Unknown; }
    }
    Ok(document)
}

fn infer_plate(wells: &[ParsedWell]) -> PlateFormat {
    let max_row = wells.iter().filter_map(|well| well.position.map(|position| position.row)).max().unwrap_or(7);
    let max_column = wells.iter().filter_map(|well| well.position.map(|position| position.column)).max().unwrap_or(11);
    if max_row >= 8 || max_column >= 12 { PlateFormat::Wells384 } else { PlateFormat::Wells96 }
}

fn detect_plate(bytes: &[u8]) -> Option<PlateFormat> {
    let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    if text.contains("384") || text.contains("rows=\"16\"") || text.contains("columns=\"24\"") { Some(PlateFormat::Wells384) } else if text.contains("96") || text.contains("rows=\"8\"") || text.contains("columns=\"12\"") { Some(PlateFormat::Wells96) } else { None }
}

fn parse_xml(name: &str, bytes: &[u8]) -> Result<Vec<ParsedWell>, String> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(true);
    let mut buffer = Vec::new();
    let mut wells = Vec::new();
    let mut current: Option<ParsedWell> = None;
    let mut tag_stack: Vec<String> = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) => {
                let tag = local(event.name().as_ref());
                if is_well_tag(&tag) {
                    if let Some(previous) = current.take() { wells.push(previous); }
                    let mut parsed = ParsedWell::default();
                    let mut position = None;
                    let mut row = None;
                    let mut column = None;
                    for attribute in event.attributes().flatten() {
                        let key = local(attribute.key.as_ref());
                        let value = attribute.normalized_value(XmlVersion::Implicit1_0).map_err(|error| error.to_string())?.into_owned();
                        match key.as_str() { "id" | "well" | "position" | "name" => position = parse_position(&value), "row" => row = value.parse::<u8>().ok(), "column" | "col" => column = value.parse::<u8>().ok(), _ => {} }
                    }
                    parsed.position = position.or_else(|| match (row, column) { (Some(r), Some(c)) => WellPosition::new(r.saturating_sub(1), c.saturating_sub(1)), _ => None });
                    current = Some(parsed);
                }
                if let Some(well) = current.as_mut() { if tag.contains("melt") { well.in_melt = true; } }
                tag_stack.push(tag);
            }
            Ok(Event::Empty(event)) => {
                let tag = local(event.name().as_ref());
                if let Some(well) = current.as_mut() { parse_point_attributes(well, &tag, &event); }
            }
            Ok(Event::Text(text)) => {
                if let Some(well) = current.as_mut() {
                    let tag = tag_stack.last().cloned().unwrap_or_default();
                    let value = text.as_ref().to_string();
                    consume_text(well, &tag, &value);
                }
            }
            Ok(Event::End(event)) => {
                let tag = local(event.name().as_ref());
                if is_well_tag(&tag) { if let Some(well) = current.take() { wells.push(well); } }
                if let Some(well) = current.as_mut() { if tag.contains("melt") { well.in_melt = false; } }
                let _ = tag_stack.pop();
            }
            Ok(Event::Eof) => break,
            Err(error) => return Err(format!("XML 解析失败: {}", error)),
            _ => {}
        }
        buffer.clear();
    }
    if let Some(well) = current { wells.push(well); }
    let wells = wells.into_iter().filter(|well| well.position.is_some()).collect::<Vec<_>>();
    if wells.is_empty() { Err(format!("{} 中没有包含可识别孔位", name)) } else { Ok(wells) }
}

fn parse_point_attributes(well: &mut ParsedWell, tag: &str, event: &quick_xml::events::BytesStart<'_>) {
    let mut x = None; let mut y = None;
    for attribute in event.attributes().flatten() {
        let key = local(attribute.key.as_ref());
        let Ok(value) = attribute.normalized_value(XmlVersion::Implicit1_0) else { continue; };
        let number = value.parse::<f64>().ok();
        match key.as_str() { "cycle" | "temperature" | "temp" | "x" => x = number, "rfu" | "fluorescence" | "y" | "value" => y = number, "cq" | "ct" => well.cq = number.filter(|value| value.is_finite()), "channel" | "dye" => well.channel = value.into_owned(), _ => {} }
    }
    if let (Some(x), Some(y)) = (x, y) { if tag.contains("melt") || tag.contains("temperature") { well.melt.push((x, y)); } else { well.amplification.push((x, y)); } }
}

fn consume_text(well: &mut ParsedWell, tag: &str, value: &str) {
    let normalized = value.trim();
    let number = normalized.parse::<f64>().ok().filter(|value| value.is_finite());
    match tag { "sample" | "samplename" | "sampleid" => well.sample = normalized.to_string(), "target" | "targetname" | "assay" => well.target = normalized.to_string(), "channel" | "dye" => well.channel = normalized.to_string(), "cq" | "ct" | "cqvalue" | "ctvalue" => well.cq = number, "cycle" => well.pending_x = number, "temperature" | "temp" | "tempc" => well.pending_x = number, "rfu" | "fluorescence" | "fluorescencevalue" | "value" => { well.pending_rfu = number; if let (Some(x), Some(y)) = (well.pending_x.take(), well.pending_rfu.take()) { if well.in_melt { well.melt.push((x, y)); } else { well.amplification.push((x, y)); } } }, _ => {} }
}

fn local(value: &str) -> String { value.rsplit(':').next().unwrap_or(value).to_ascii_lowercase() }
fn is_well_tag(tag: &str) -> bool { matches!(tag, "well" | "react" | "reaction" | "wellresult" | "welldata") || tag.ends_with("well") || tag.ends_with("react") }
fn parse_position(value: &str) -> Option<WellPosition> {
    WellPosition::parse(value).or_else(|| value.trim().parse::<u16>().ok().and_then(|index| {
        let index = index.checked_sub(1)?;
        WellPosition::new((index / 12) as u8, (index % 12) as u8)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_undetermined_and_curve_points() {
        let xml = br#"<run><well id="A1"><sample>S1</sample><target>GAPDH</target><cq>Undetermined</cq><amplification><cycle>1</cycle><rfu>10</rfu></amplification><meltCurve><temperature>80</temperature><rfu>20</rfu><temperature>81</temperature><rfu>10</rfu></meltCurve></well></run>"#;
        let wells = parse_xml("fixture.xml", xml).expect("well parses");
        assert_eq!(wells.len(), 1);
        assert_eq!(wells[0].position.expect("position").label(), "A01");
        assert_eq!(wells[0].cq, None);
        assert_eq!(wells[0].amplification.len(), 1);
        assert_eq!(wells[0].melt.len(), 2);
    }

    #[test]
    fn numeric_reaction_id_is_mapped_to_plate_coordinate() {
        let wells = parse_xml("fixture.xml", br#"<run><react id="13"><cq>21.2</cq></react></run>"#).expect("well parses");
        assert_eq!(wells[0].position.expect("position").label(), "B01");
    }
}
