//! Pure Rust styled OOXML `.xlsx` workbook writer for multi-cluster Enrichr
//! reports (port of the `Enrichr_Top10.pyw` workbook styling and sheets,
//! supporting both `Top N` and `All` terms per library).

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use mynx_contracts::enrichr::{
    EnrichrRunResult, EnrichrTermResult, EnrichrXlsxExportRequest,
};
use mynx_contracts::task::MynxError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const TAB_PALETTE: [&str; 8] = [
    "4E79A7", "C07A35", "59A14F", "8A6BA8", "B85C5C", "4E9C99", "B99A32", "8A8A8A",
];

fn xml_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        // Strip ASCII control chars invalid in XML 1.0 except tab/newline/cr
        if ch.is_control() && ch != '\t' && ch != '\n' && ch != '\r' {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn col_letter(mut col_1based: usize) -> String {
    let mut s = String::new();
    while col_1based > 0 {
        let rem = (col_1based - 1) % 26;
        s.insert(0, (b'A' + rem as u8) as char);
        col_1based = (col_1based - 1) / 26;
    }
    s
}

fn cell_ref(row: usize, col: usize) -> String {
    format!("{}{row}", col_letter(col))
}

fn display_len(s: &str) -> usize {
    s.chars()
        .map(|c| if (c as u32) > 127 { 2 } else { 1 })
        .sum()
}

fn sheet_safe_name(raw: &str, used: &mut HashSet<String>) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') {
                '_'
            } else {
                c
            }
        })
        .take(28)
        .collect();
    let trimmed = cleaned.trim().trim_matches('\'');
    let base = if trimmed.is_empty() {
        "sheet".to_string()
    } else {
        trimmed.to_string()
    };
    let mut candidate = base.clone();
    let mut i = 2usize;
    while used.contains(&candidate.to_ascii_lowercase()) {
        let prefix: String = base.chars().take(24).collect();
        candidate = format!("{prefix}_{i}");
        i += 1;
    }
    used.insert(candidate.to_ascii_lowercase());
    candidate
}

fn today_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn gene_preview_str(genes: &[String], include_all: bool) -> String {
    let cap = if include_all { 500 } else { 20 };
    let shown: Vec<&str> = genes.iter().take(cap).map(String::as_str).collect();
    let mut s = shown.join("; ");
    if genes.len() > cap {
        s.push_str(&format!("  … (+{} more)", genes.len() - cap));
    }
    // Excel hard limit is 32,767 chars per cell
    if s.chars().count() > 32_000 {
        s = s.chars().take(31_980).collect::<String>() + "…";
    }
    s
}

struct CellSpec {
    col: usize,
    val: CellValOwned,
    style: usize,
}

#[derive(Clone)]
enum CellValOwned {
    Blank,
    Str(String),
    Num(f64),
    Int(u64),
}

struct RowSpec {
    row: usize,
    height: Option<f64>,
    cells: Vec<CellSpec>,
}

struct SheetBuild {
    name: String,
    tab_color: String,
    freeze_pane: Option<(usize, usize)>, // (colSplit, rowSplit) e.g. (2, 1) -> C2
    auto_filter: Option<String>,
    col_widths: Vec<f64>,
    merges: Vec<String>,
    rows: Vec<RowSpec>,
    p_scale_ranges: Vec<String>,
    databar_ranges: Vec<String>,
    landscape: bool,
    zoom: u32,
    print_title_row1: bool,
    print_area: Option<String>,
}

// Style IDs matching `build_styles_xml`:
const ST_HEADER: usize = 1;
const ST_COVER_TITLE: usize = 2;
const ST_COVER_SUB: usize = 3;
const ST_BAND: usize = 4;
const ST_SUMMARY_BAR: usize = 6;
const ST_KV_LABEL_WHITE: usize = 7;
const ST_KV_LABEL_ZEBRA: usize = 8;
const ST_KV_VAL_WHITE: usize = 9;
const ST_KV_VAL_ZEBRA: usize = 10;
const ST_KV_HEAD: usize = 11;
const ST_FOOTER: usize = 12;
const ST_LIB_WHITE: usize = 17;
const ST_LIB_ZEBRA: usize = 18;
const ST_LIB_WHITE_RULE: usize = 19;
const ST_LIB_ZEBRA_RULE: usize = 20;
const ST_TERM_WRAP_WHITE: usize = 21;
const ST_TERM_WRAP_ZEBRA: usize = 22;
const ST_TERM_TOP1_WHITE: usize = 23;
const ST_TERM_TOP1_ZEBRA: usize = 24;
const ST_TERM_WRAP_WHITE_RULE: usize = 25;
const ST_TERM_WRAP_ZEBRA_RULE: usize = 26;
const ST_TERM_TOP1_WHITE_RULE: usize = 27;
const ST_TERM_TOP1_ZEBRA_RULE: usize = 28;
const ST_GENES_WHITE: usize = 29;
const ST_GENES_ZEBRA: usize = 30;
const ST_GENES_WHITE_RULE: usize = 31;
const ST_GENES_ZEBRA_RULE: usize = 32;
const ST_INT_CENTER_WHITE: usize = 33;
const ST_INT_CENTER_ZEBRA: usize = 34;
const ST_INT_CENTER_WHITE_RULE: usize = 35;
const ST_INT_CENTER_ZEBRA_RULE: usize = 36;
const ST_RANK1: usize = 37;
const ST_RANK1_RULE: usize = 38;
const ST_SCI_WHITE: usize = 39;
const ST_SCI_ZEBRA: usize = 40;
const ST_SCI_WHITE_RULE: usize = 41;
const ST_SCI_ZEBRA_RULE: usize = 42;
const ST_SCI_SIG_WHITE: usize = 43;
const ST_SCI_SIG_ZEBRA: usize = 44;
const ST_SCI_SIG_WHITE_RULE: usize = 45;
const ST_SCI_SIG_ZEBRA_RULE: usize = 46;
const ST_DEC2_WHITE: usize = 47;
const ST_DEC2_ZEBRA: usize = 48;
const ST_DEC2_WHITE_RULE: usize = 49;
const ST_DEC2_ZEBRA_RULE: usize = 50;
const ST_DEC1_WHITE: usize = 51;
const ST_DEC1_ZEBRA: usize = 52;
const ST_DEC1_WHITE_RULE: usize = 53;
const ST_DEC1_ZEBRA_RULE: usize = 54;
const ST_GENE_CELL_WHITE: usize = 55;
const ST_GENE_CELL_ZEBRA: usize = 56;
// Category styles: base = 57, paired (regular + top_rule) for 9 categories (57..75)
const ST_CAT_BASE: usize = 57;
// Genes sheet custom tab-palette headers: 75..83
const ST_GENES_HDR_BASE: usize = 75;

fn category_index(cat: &str) -> usize {
    match cat {
        "Transcription" => 0,
        "Pathways" => 1,
        "Ontologies" => 2,
        "Cell Types" => 3,
        "Diseases/Drugs" => 4,
        "Misc" => 5,
        "Crowd" => 6,
        "Legacy" => 7,
        _ => 8,
    }
}

fn cat_style_id(cat: &str, new_rule: bool) -> usize {
    ST_CAT_BASE + category_index(cat) * 2 + usize::from(new_rule)
}

fn build_theme_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="MynxTheme">
  <a:themeElements>
    <a:clrScheme name="MynxEnrichr">
      <a:dk1><a:srgbClr val="1B2B27"/></a:dk1>
      <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="0E5140"/></a:dk2>
      <a:lt2><a:srgbClr val="EAF0ED"/></a:lt2>
      <a:accent1><a:srgbClr val="0E5140"/></a:accent1>
      <a:accent2><a:srgbClr val="CDE860"/></a:accent2>
      <a:accent3><a:srgbClr val="4E79A7"/></a:accent3>
      <a:accent4><a:srgbClr val="C07A35"/></a:accent4>
      <a:accent5><a:srgbClr val="59A14F"/></a:accent5>
      <a:accent6><a:srgbClr val="8A6BA8"/></a:accent6>
      <a:hlink><a:srgbClr val="0E5140"/></a:hlink>
      <a:folHlink><a:srgbClr val="64756F"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="MynxFonts">
      <a:majorFont>
        <a:latin typeface="Times New Roman"/>
        <a:ea typeface="等线"/>
        <a:cs typeface=""/>
      </a:majorFont>
      <a:minorFont>
        <a:latin typeface="Times New Roman"/>
        <a:ea typeface="等线"/>
        <a:cs typeface=""/>
      </a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="MynxFmt">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>
"#
    .to_string()
}

fn build_styles_xml() -> String {
    let mut xml = String::with_capacity(8192);
    xml.push_str(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="3">
    <numFmt numFmtId="164" formatCode="0.00E+00"/>
    <numFmt numFmtId="165" formatCode="0.00"/>
    <numFmt numFmtId="166" formatCode="0.0"/>
  </numFmts>
  <fonts count="19">
    <font><sz val="9.5"/><color rgb="FF1B2B27"/><name val="Times New Roman"/></font>
    <font><b/><sz val="10"/><color rgb="FFFFFFFF"/><name val="Times New Roman"/></font>
    <font><b/><sz val="22"/><color rgb="FFFFFFFF"/><name val="Times New Roman"/></font>
    <font><sz val="10.5"/><color rgb="FF0E5140"/><name val="Times New Roman"/></font>
    <font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9.5"/><color rgb="FF0E5140"/><name val="Times New Roman"/></font>
    <font><i/><sz val="8"/><color rgb="FF64756F"/><name val="Times New Roman"/></font>
    <font><sz val="9.5"/><color rgb="FF0E5140"/><name val="Times New Roman"/></font>
    <font><sz val="9"/><color rgb="FF64756F"/><name val="Times New Roman"/></font>
    <font><b/><sz val="11"/><color rgb="FF0E5140"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9"/><color rgb="FF2F5597"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9"/><color rgb="FF9C5A16"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9"/><color rgb="FF3B6E3B"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9"/><color rgb="FF9C4040"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9"/><color rgb="FF6E4B7B"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9"/><color rgb="FF2E7A74"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9"/><color rgb="FF8A6D00"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9"/><color rgb="FF5A5A5A"/><name val="Times New Roman"/></font>
    <font><b/><sz val="9"/><color rgb="FF555555"/><name val="Times New Roman"/></font>
  </fonts>
  <fills count="23">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF0E5140"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFEAF0ED"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFF4F7F6"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFFFFFFF"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFEDF3CC"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFDCE6F1"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFFBE9D8"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFE2EFDA"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFF7DEDE"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFEADDEA"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFDAF1EF"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFFBF1CC"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFE8E8E8"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFEEEEEE"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF4E79A7"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFC07A35"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF59A14F"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF8A6BA8"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFB85C5C"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF4E9C99"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFB99A32"/></patternFill></fill>
  </fills>
  <borders count="7">
    <border><left/><right/><top/><bottom/><diagonal/></border>
    <border><left/><right/><top/><bottom style="medium"><color rgb="FFCDE860"/></bottom><diagonal/></border>
    <border><left style="medium"><color rgb="FFCDE860"/></left><right/><top/><bottom/><diagonal/></border>
    <border><left/><right/><top/><bottom style="hair"><color rgb="FFDCE5E1"/></bottom><diagonal/></border>
    <border><left/><right/><top style="medium"><color rgb="FF9CB3AB"/></top><bottom style="hair"><color rgb="FFDCE5E1"/></bottom><diagonal/></border>
    <border><left/><right/><top style="medium"><color rgb="FFCDE860"/></top><bottom/><diagonal/></border>
    <border><left/><right/><top/><bottom style="thin"><color rgb="FF9CB3AB"/></bottom><diagonal/></border>
  </borders>
  <cellStyleXfs count="1">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>
  </cellStyleXfs>
  <cellXfs count="82">
"#,
    );

    let xf = |font: usize, fill: usize, border: usize, numfmt: usize, align: &str| -> String {
        format!(
            "    <xf numFmtId=\"{numfmt}\" fontId=\"{font}\" fillId=\"{fill}\" borderId=\"{border}\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"{}>\n      {align}\n    </xf>\n",
            if numfmt > 0 { " applyNumberFormat=\"1\"" } else { "" }
        )
    };
    let al_left = r#"<alignment horizontal="left" vertical="center" indent="1"/>"#;
    let al_wrap = r#"<alignment horizontal="left" vertical="center" wrapText="1" indent="1"/>"#;
    let al_center = r#"<alignment horizontal="center" vertical="center"/>"#;
    let al_hdr = r#"<alignment horizontal="center" vertical="center" wrapText="1"/>"#;

    // 0: default
    xml.push_str(&xf(0, 0, 0, 0, al_left));
    // 1: header
    xml.push_str(&xf(1, 2, 1, 0, al_hdr));
    // 2: cover title
    xml.push_str(&xf(2, 2, 0, 0, al_left));
    // 3: cover sub
    xml.push_str(&xf(3, 3, 1, 0, al_left));
    // 4: section band
    xml.push_str(&xf(4, 2, 2, 0, al_left));
    // 5: panel title
    xml.push_str(&xf(5, 3, 6, 0, al_left));
    // 6: summary strip
    xml.push_str(&xf(9, 4, 0, 0, al_center));
    // 7..10: kv label/val white/zebra
    xml.push_str(&xf(5, 5, 3, 0, al_left));
    xml.push_str(&xf(5, 4, 3, 0, al_left));
    xml.push_str(&xf(0, 5, 3, 0, al_wrap));
    xml.push_str(&xf(0, 4, 3, 0, al_wrap));
    // 11: kv head
    xml.push_str(&xf(5, 3, 6, 0, al_left));
    // 12: footer
    xml.push_str(&xf(6, 0, 5, 0, al_left));
    // 13..16: body left white/zebra/white_rule/zebra_rule
    xml.push_str(&xf(0, 5, 3, 0, al_left));
    xml.push_str(&xf(0, 4, 3, 0, al_left));
    xml.push_str(&xf(0, 5, 4, 0, al_left));
    xml.push_str(&xf(0, 4, 4, 0, al_left));
    // 17..20: lib white/zebra/rule
    xml.push_str(&xf(7, 5, 3, 0, al_left));
    xml.push_str(&xf(7, 4, 3, 0, al_left));
    xml.push_str(&xf(7, 5, 4, 0, al_left));
    xml.push_str(&xf(7, 4, 4, 0, al_left));
    // 21..28: term wrap regular + top1 + rule
    xml.push_str(&xf(0, 5, 3, 0, al_wrap));
    xml.push_str(&xf(0, 4, 3, 0, al_wrap));
    xml.push_str(&xf(5, 5, 3, 0, al_wrap));
    xml.push_str(&xf(5, 4, 3, 0, al_wrap));
    xml.push_str(&xf(0, 5, 4, 0, al_wrap));
    xml.push_str(&xf(0, 4, 4, 0, al_wrap));
    xml.push_str(&xf(5, 5, 4, 0, al_wrap));
    xml.push_str(&xf(5, 4, 4, 0, al_wrap));
    // 29..32: genes wrap muted
    xml.push_str(&xf(8, 5, 3, 0, al_wrap));
    xml.push_str(&xf(8, 4, 3, 0, al_wrap));
    xml.push_str(&xf(8, 5, 4, 0, al_wrap));
    xml.push_str(&xf(8, 4, 4, 0, al_wrap));
    // 33..36: int center
    xml.push_str(&xf(0, 5, 3, 0, al_center));
    xml.push_str(&xf(0, 4, 3, 0, al_center));
    xml.push_str(&xf(0, 5, 4, 0, al_center));
    xml.push_str(&xf(0, 4, 4, 0, al_center));
    // 37..38: rank 1 highlight
    xml.push_str(&xf(5, 6, 3, 0, al_center));
    xml.push_str(&xf(5, 6, 4, 0, al_center));
    // 39..46: sci normal & sig bold (164)
    xml.push_str(&xf(0, 5, 3, 164, al_center));
    xml.push_str(&xf(0, 4, 3, 164, al_center));
    xml.push_str(&xf(0, 5, 4, 164, al_center));
    xml.push_str(&xf(0, 4, 4, 164, al_center));
    xml.push_str(&xf(5, 5, 3, 164, al_center));
    xml.push_str(&xf(5, 4, 3, 164, al_center));
    xml.push_str(&xf(5, 5, 4, 164, al_center));
    xml.push_str(&xf(5, 4, 4, 164, al_center));
    // 47..50: dec2 (165)
    xml.push_str(&xf(0, 5, 3, 165, al_center));
    xml.push_str(&xf(0, 4, 3, 165, al_center));
    xml.push_str(&xf(0, 5, 4, 165, al_center));
    xml.push_str(&xf(0, 4, 4, 165, al_center));
    // 51..54: dec1 (166)
    xml.push_str(&xf(0, 5, 3, 166, al_center));
    xml.push_str(&xf(0, 4, 3, 166, al_center));
    xml.push_str(&xf(0, 5, 4, 166, al_center));
    xml.push_str(&xf(0, 4, 4, 166, al_center));
    // 55..56: genes sheet cell center
    xml.push_str(&xf(0, 5, 3, 0, al_center));
    xml.push_str(&xf(0, 4, 3, 0, al_center));
    // 57..74: 9 categories * 2 (regular, top rule)
    for idx in 0..9usize {
        xml.push_str(&xf(10 + idx, 7 + idx, 3, 0, al_left));
        xml.push_str(&xf(10 + idx, 7 + idx, 4, 0, al_left));
    }
    // 75..81: 7 tab fills for Genes sheet headers (fill 16..22, last falls back cleanly)
    for fidx in 16..23usize {
        xml.push_str(&xf(1, fidx, 1, 0, al_hdr));
    }

    xml.push_str("  </cellXfs>\n</styleSheet>\n");
    xml
}

fn render_sheet_xml(sheet: &SheetBuild) -> String {
    let mut xml = String::with_capacity(65_536);
    xml.push_str(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
"#,
    );
    xml.push_str("  <sheetPr>");
    if !sheet.tab_color.is_empty() {
        xml.push_str(&format!("<tabColor rgb=\"FF{}\"/>", sheet.tab_color));
    }
    xml.push_str("<pageSetUpPr fitToPage=\"1\"/></sheetPr>\n");
    xml.push_str(&format!(
        "  <sheetViews><sheetView showGridLines=\"0\" zoomScale=\"{}\" workbookViewId=\"0\">",
        sheet.zoom
    ));
    if let Some((cs, rs)) = sheet.freeze_pane {
        if cs > 0 || rs > 0 {
            let top_left = cell_ref(rs + 1, cs + 1);
            let active_pane = match (cs > 0, rs > 0) {
                (true, true) => "bottomRight",
                (false, true) => "bottomLeft",
                (true, false) => "topRight",
                (false, false) => "topLeft",
            };
            xml.push_str("<pane");
            if cs > 0 {
                xml.push_str(&format!(" xSplit=\"{cs}\""));
            }
            if rs > 0 {
                xml.push_str(&format!(" ySplit=\"{rs}\""));
            }
            xml.push_str(&format!(
                " topLeftCell=\"{top_left}\" activePane=\"{active_pane}\" state=\"frozen\"/>"
            ));
        }
    }
    xml.push_str("</sheetView></sheetViews>\n");
    xml.push_str("  <sheetFormatPr defaultRowHeight=\"15\"/>\n");
    if !sheet.col_widths.is_empty() {
        xml.push_str("  <cols>\n");
        for (i, &w) in sheet.col_widths.iter().enumerate() {
            let idx = i + 1;
            xml.push_str(&format!(
                "    <col min=\"{idx}\" max=\"{idx}\" width=\"{w:.2}\" customWidth=\"1\"/>\n"
            ));
        }
        xml.push_str("  </cols>\n");
    }

    xml.push_str("  <sheetData>\n");
    for row in &sheet.rows {
        let h_attr = row
            .height
            .map(|h| format!(" ht=\"{h:.1}\" customHeight=\"1\""))
            .unwrap_or_default();
        xml.push_str(&format!("    <row r=\"{}\"{h_attr}>\n", row.row));
        for cell in &row.cells {
            let r_ref = cell_ref(row.row, cell.col);
            match &cell.val {
                CellValOwned::Blank => {
                    xml.push_str(&format!("      <c r=\"{r_ref}\" s=\"{}\"/>\n", cell.style));
                }
                CellValOwned::Str(txt) => {
                    xml.push_str(&format!(
                        "      <c r=\"{r_ref}\" s=\"{}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>\n",
                        cell.style,
                        xml_esc(txt)
                    ));
                }
                CellValOwned::Int(v) => {
                    xml.push_str(&format!(
                        "      <c r=\"{r_ref}\" s=\"{}\"><v>{v}</v></c>\n",
                        cell.style
                    ));
                }
                CellValOwned::Num(v) => {
                    if v.is_finite() {
                        xml.push_str(&format!(
                            "      <c r=\"{r_ref}\" s=\"{}\"><v>{v}</v></c>\n",
                            cell.style
                        ));
                    } else {
                        xml.push_str(&format!(
                            "      <c r=\"{r_ref}\" s=\"{}\" t=\"inlineStr\"><is><t>Infinity</t></is></c>\n",
                            cell.style
                        ));
                    }
                }
            }
        }
        xml.push_str("    </row>\n");
    }
    xml.push_str("  </sheetData>\n");

    if let Some(ref af) = sheet.auto_filter {
        xml.push_str(&format!("  <autoFilter ref=\"{af}\"/>\n"));
    }

    if !sheet.merges.is_empty() {
        xml.push_str(&format!(
            "  <mergeCells count=\"{}\">\n",
            sheet.merges.len()
        ));
        for m in &sheet.merges {
            xml.push_str(&format!("    <mergeCell ref=\"{m}\"/>\n"));
        }
        xml.push_str("  </mergeCells>\n");
    }

    for rng in &sheet.p_scale_ranges {
        xml.push_str(&format!(
            "  <conditionalFormatting sqref=\"{rng}\">\n    <cfRule type=\"colorScale\" priority=\"1\">\n      <colorScale>\n        <cfvo type=\"num\" val=\"0\"/>\n        <cfvo type=\"num\" val=\"0.05\"/>\n        <cfvo type=\"num\" val=\"1\"/>\n        <color rgb=\"FFCDE3D2\"/>\n        <color rgb=\"FFEAF3EC\"/>\n        <color rgb=\"FFFFFFFF\"/>\n      </colorScale>\n    </cfRule>\n  </conditionalFormatting>\n"
        ));
    }
    for rng in &sheet.databar_ranges {
        xml.push_str(&format!(
            "  <conditionalFormatting sqref=\"{rng}\">\n    <cfRule type=\"dataBar\" priority=\"2\">\n      <dataBar showValue=\"1\">\n        <cfvo type=\"min\"/>\n        <cfvo type=\"max\"/>\n        <color rgb=\"FF0E5140\"/>\n      </dataBar>\n    </cfRule>\n  </conditionalFormatting>\n"
        ));
    }

    let orient = if sheet.landscape { "landscape" } else { "portrait" };
    let paper = if sheet.landscape { 8 } else { 9 }; // 8 = A3, 9 = A4
    xml.push_str(
        "  <printOptions horizontalCentered=\"1\"/>\n  <pageMargins left=\"0.35\" right=\"0.35\" top=\"0.5\" bottom=\"0.5\" header=\"0.25\" footer=\"0.25\"/>\n",
    );
    xml.push_str(&format!(
        "  <pageSetup paperSize=\"{paper}\" orientation=\"{orient}\" fitToWidth=\"1\" fitToHeight=\"0\"/>\n"
    ));
    let foot_txt = format!("&amp;L&amp;&quot;Times New Roman&quot;&amp;8Enrichr · Enrichment Report&amp;C&amp;&quot;Times New Roman&quot;&amp;8&amp;P / &amp;N&amp;R&amp;&quot;Times New Roman&quot;&amp;8{}", today_iso());
    xml.push_str(&format!("  <headerFooter><oddFooter>{foot_txt}</oddFooter></headerFooter>\n"));
    let _ = (sheet.print_title_row1, &sheet.print_area);
    xml.push_str("</worksheet>\n");
    xml
}

fn pick_terms_for_library<'a>(
    terms: &'a [&'a EnrichrTermResult],
    top_n: u32,
) -> Vec<&'a EnrichrTermResult> {
    let mut sorted: Vec<&EnrichrTermResult> = terms.to_vec();
    sorted.sort_by(|a, b| {
        a.rank.cmp(&b.rank).then_with(|| {
            let cs_a = if a.combined_score_infinite { f64::INFINITY } else { a.combined_score };
            let cs_b = if b.combined_score_infinite { f64::INFINITY } else { b.combined_score };
            cs_b.total_cmp(&cs_a)
        })
    });
    if top_n > 0 {
        sorted.truncate(top_n as usize);
    }
    sorted
}

fn estimate_row_height(term: &str, genes: &str) -> f64 {
    let l1 = (display_len(term) as f64 / 56.0).ceil();
    let l2 = (display_len(genes) as f64 / 62.0).ceil();
    let lines = l1.max(l2).max(1.0);
    (15.5 * lines + 6.0).min(90.0)
}

fn make_row(row: usize, height: Option<f64>, specs: Vec<(usize, CellValOwned, usize)>) -> RowSpec {
    RowSpec {
        row,
        height,
        cells: specs
            .into_iter()
            .map(|(col, val, style)| CellSpec { col, val, style })
            .collect(),
    }
}

/// Generate a styled multi-sheet `.xlsx` report matching `Enrichr_Top10.pyw`.
pub fn write_enrichr_xlsx(request: &EnrichrXlsxExportRequest) -> Result<(), MynxError> {
    if request.target_path.trim().is_empty() {
        return Err(MynxError::validation("输出路径不能为空"));
    }
    let res: &EnrichrRunResult = &request.result;
    if res.clusters.is_empty() {
        return Err(MynxError::validation("暂无可导出的富集结果"));
    }

    if let Some(parent) = Path::new(&request.target_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| MynxError::io(format!("创建输出目录失败: {e}")))?;
        }
    }

    let cat_of = |lib: &str| -> String {
        request
            .categories
            .get(lib)
            .cloned()
            .unwrap_or_else(|| "Other".to_string())
    };

    let libs: Vec<(String, String)> = res
        .libraries
        .iter()
        .map(|l| (l.clone(), cat_of(l)))
        .collect();
    let scope_tag = if request.top_n == 0 {
        "All".to_string()
    } else {
        format!("Top{}", request.top_n)
    };
    let scope_desc = if request.top_n == 0 {
        format!("Enrichr 全部所选 {} 个基因集库；每库保留全部条目（All）", libs.len())
    } else {
        format!(
            "Enrichr 所选 {} 个基因集库；每库取前 {} 条",
            libs.len(),
            request.top_n
        )
    };
    let source_label = res
        .source_label
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Mynx RNA-seq / Enrichr 交互工作区");

    let mut sheets: Vec<SheetBuild> = Vec::new();
    let today = today_iso();

    // ── Sheet 1: README ─────────────────────────────────────────────────────
    {
        let mut rows = Vec::new();
        let mut merges = Vec::new();
        rows.push(make_row(
            2,
            Some(48.0),
            vec![
                (2, CellValOwned::Str("ENRICHR  ·  ENRICHMENT REPORT".into()), ST_COVER_TITLE),
                (3, CellValOwned::Blank, ST_COVER_TITLE),
                (4, CellValOwned::Blank, ST_COVER_TITLE),
            ],
        ));
        merges.push("B2:D2".into());

        rows.push(make_row(
            3,
            Some(26.0),
            vec![
                (
                    2,
                    CellValOwned::Str(format!("RNA-seq 多簇功能富集汇总     |     {today}")),
                    ST_COVER_SUB,
                ),
                (3, CellValOwned::Blank, ST_COVER_SUB),
                (4, CellValOwned::Blank, ST_COVER_SUB),
            ],
        ));
        merges.push("B3:D3".into());

        let summary_txt = if request.top_n == 0 {
            format!("{} LIBRARIES   ·   {} CLUSTERS   ·   ALL TERMS", libs.len(), res.clusters.len())
        } else {
            format!(
                "{} LIBRARIES   ·   {} CLUSTERS   ·   TOP {} TERMS PER LIBRARY",
                libs.len(),
                res.clusters.len(),
                request.top_n
            )
        };
        rows.push(make_row(
            4,
            Some(26.0),
            vec![
                (2, CellValOwned::Str(summary_txt), ST_SUMMARY_BAR),
                (3, CellValOwned::Blank, ST_SUMMARY_BAR),
                (4, CellValOwned::Blank, ST_SUMMARY_BAR),
            ],
        ));
        merges.push("B4:D4".into());
        rows.push(make_row(5, Some(10.0), Vec::new()));

        let mut r = 6usize;
        let push_band = |rows: &mut Vec<RowSpec>, merges: &mut Vec<String>, r: &mut usize, txt: &str| {
            rows.push(make_row(
                *r,
                Some(26.0),
                vec![
                    (2, CellValOwned::Str(txt.into()), ST_BAND),
                    (3, CellValOwned::Blank, ST_BAND),
                    (4, CellValOwned::Blank, ST_BAND),
                ],
            ));
            merges.push(format!("B{r}:D{r}"));
            *r += 1;
        };
        let push_kv = |rows: &mut Vec<RowSpec>, r: &mut usize, k: &str, v: &str| {
            let zebra = *r % 2 == 0;
            let ls = if zebra { ST_KV_LABEL_ZEBRA } else { ST_KV_LABEL_WHITE };
            let vs = if zebra { ST_KV_VAL_ZEBRA } else { ST_KV_VAL_WHITE };
            let lines = ((display_len(v) as f64) / 88.0).ceil().max(1.0);
            let h = (15.0 * lines + 6.0).max(21.0);
            rows.push(make_row(
                *r,
                Some(h),
                vec![
                    (2, CellValOwned::Str(k.into()), ls),
                    (3, CellValOwned::Str(v.into()), vs),
                    (4, CellValOwned::Blank, vs),
                ],
            ));
            *r += 1;
        };

        push_band(&mut rows, &mut merges, &mut r, "GENERAL / 概况");
        push_kv(&mut rows, &mut r, "生成日期", &today);
        push_kv(&mut rows, &mut r, "数据来源", source_label);
        let stat_method = if res.used_background {
            format!(
                "Speedrichr 自定义背景 Fisher 精确检验（背景 {} 个基因），BH 校正",
                res.background_gene_count
            )
        } else {
            "Enrichr 默认 Fisher 精确检验（背景 = 全基因组/各库），BH 校正".into()
        };
        push_kv(&mut rows, &mut r, "统计方法", &stat_method);
        push_kv(&mut rows, &mut r, "收录范围", &scope_desc);
        push_kv(&mut rows, &mut r, "排序口径", "库内按 Rank / Combined Score 排列；保留簇与数据库顺序");
        rows.push(make_row(r, Some(8.0), Vec::new()));
        r += 1;

        push_band(&mut rows, &mut merges, &mut r, "CLUSTERS & SUBMISSION / 簇与提交");
        for cl in &res.clusters {
            let uid = cl
                .user_list_id
                .map(|id| id.to_string())
                .unwrap_or_else(|| "—".into());
            push_kv(
                &mut rows,
                &mut r,
                &cl.cluster_name,
                &format!("{} 个基因 · Enrichr userListId = {uid}", cl.input_gene_count),
            );
        }
        rows.push(make_row(r, Some(8.0), Vec::new()));
        r += 1;

        push_band(&mut rows, &mut merges, &mut r, "HOW TO READ / 阅读指南");
        rows.push(make_row(
            r,
            Some(20.0),
            vec![
                (2, CellValOwned::Str("字段 Field".into()), ST_KV_HEAD),
                (3, CellValOwned::Str("说明 Description".into()), ST_KV_HEAD),
                (4, CellValOwned::Blank, ST_KV_HEAD),
            ],
        ));
        r += 1;
        for (k, v) in [
            ("Category / Library", "Enrichr 数据库大类与库名；Category 以色块区分"),
            ("Rank", "该库内排名；每库第 1 名浅绿底纹高亮显示"),
            ("Term / Overlap", "富集条目名称；簇基因与条目的重叠基因数"),
            ("Genes", "重叠基因列表（可选前 20 个或全部）"),
            ("P / adj P", "Fisher 精确检验 P 值与 BH 校正后 P 值；色阶越深越显著"),
            ("Odds / Combined", "Odds Ratio 与 Combined Score，配深墨绿数据条"),
        ] {
            push_kv(&mut rows, &mut r, k, v);
        }
        rows.push(make_row(r, Some(8.0), Vec::new()));
        r += 1;

        push_band(&mut rows, &mut merges, &mut r, "NOTES / 备注");
        push_kv(&mut rows, &mut r, "配色与字体", "英文/数字 Times New Roman；中文等线；A3 横向排版、去网格线");
        push_kv(&mut rows, &mut r, "页面导航", "库索引 Index = 快速挑库；各簇分表 = 明细；基因列表 Genes = 输入清单");

        rows.push(make_row(
            r,
            Some(22.0),
            vec![
                (
                    2,
                    CellValOwned::Str("Mynx Enrichr Report  ·  Fisher exact test + BH correction  ·  maayanlab.cloud/Enrichr".into()),
                    ST_FOOTER,
                ),
                (3, CellValOwned::Blank, ST_FOOTER),
                (4, CellValOwned::Blank, ST_FOOTER),
            ],
        ));
        merges.push(format!("B{r}:D{r}"));

        sheets.push(SheetBuild {
            name: "README".into(),
            tab_color: "0E5140".into(),
            freeze_pane: None,
            auto_filter: None,
            col_widths: vec![2.5, 24.0, 92.0, 2.5],
            merges,
            rows,
            p_scale_ranges: Vec::new(),
            databar_ranges: Vec::new(),
            landscape: true,
            zoom: 100,
            print_title_row1: false,
            print_area: Some(format!("A1:D{r}")),
        });
    }

    // Group cluster terms by library for fast lookup
    let mut grouped: Vec<HashMap<&str, Vec<&EnrichrTermResult>>> =
        vec![HashMap::new(); res.clusters.len()];
    for (idx, cl) in res.clusters.iter().enumerate() {
        for tm in &cl.terms {
            grouped[idx]
                .entry(tm.library.as_str())
                .or_default()
                .push(tm);
        }
    }

    // ── Sheet 2: 库索引 Index ───────────────────────────────────────────────
    {
        let mut header_cells = vec![
            (1, CellValOwned::Str("Category".into()), ST_HEADER),
            (2, CellValOwned::Str("Library".into()), ST_HEADER),
        ];
        let mut widths = vec![15.0, 28.0];
        let mut cidx = 3usize;
        for cl in &res.clusters {
            header_cells.push((cidx, CellValOwned::Str(format!("{} Top Term", cl.cluster_name)), ST_HEADER));
            header_cells.push((cidx + 1, CellValOwned::Str(format!("{} P", cl.cluster_name)), ST_HEADER));
            widths.push(44.0);
            widths.push(12.0);
            cidx += 2;
        }
        let ncol = widths.len();
        let mut rows = vec![make_row(1, Some(30.0), header_cells)];
        let mut prev_cat = "";

        for (i, (lib, cat)) in libs.iter().enumerate() {
            let rr = i + 2;
            let zebra = i % 2 == 1;
            let new_cat = cat.as_str() != prev_cat && !prev_cat.is_empty();
            let mut cells = vec![
                (1, CellValOwned::Str(cat.clone()), cat_style_id(cat, new_cat)),
                (
                    2,
                    CellValOwned::Str(lib.clone()),
                    match (zebra, new_cat) {
                        (false, false) => ST_LIB_WHITE,
                        (true, false) => ST_LIB_ZEBRA,
                        (false, true) => ST_LIB_WHITE_RULE,
                        (true, true) => ST_LIB_ZEBRA_RULE,
                    },
                ),
            ];
            for (cl_i, _) in res.clusters.iter().enumerate() {
                let col_t = 3 + cl_i * 2;
                let col_p = col_t + 1;
                let top = grouped[cl_i]
                    .get(lib.as_str())
                    .map(|list| pick_terms_for_library(list, 1))
                    .and_then(|v| v.into_iter().next());
                let term_style = match (zebra, new_cat) {
                    (false, false) => ST_TERM_WRAP_WHITE,
                    (true, false) => ST_TERM_WRAP_ZEBRA,
                    (false, true) => ST_TERM_WRAP_WHITE_RULE,
                    (true, true) => ST_TERM_WRAP_ZEBRA_RULE,
                };
                if let Some(tm) = top {
                    cells.push((col_t, CellValOwned::Str(tm.term_name.clone()), term_style));
                    let p_style = match (zebra, new_cat) {
                        (false, false) => ST_SCI_WHITE,
                        (true, false) => ST_SCI_ZEBRA,
                        (false, true) => ST_SCI_WHITE_RULE,
                        (true, true) => ST_SCI_ZEBRA_RULE,
                    };
                    cells.push((col_p, CellValOwned::Num(tm.p_value), p_style));
                } else {
                    cells.push((col_t, CellValOwned::Str("—".into()), term_style));
                    let blank_style = match (zebra, new_cat) {
                        (false, false) => ST_INT_CENTER_WHITE,
                        (true, false) => ST_INT_CENTER_ZEBRA,
                        (false, true) => ST_INT_CENTER_WHITE_RULE,
                        (true, true) => ST_INT_CENTER_ZEBRA_RULE,
                    };
                    cells.push((col_p, CellValOwned::Str("—".into()), blank_style));
                }
            }
            rows.push(make_row(rr, Some(20.0), cells));
            prev_cat = cat.as_str();
        }

        let last_row = rows.len();
        let mut p_scales = Vec::new();
        if last_row > 1 {
            for col in (4..=ncol).step_by(2) {
                let l = col_letter(col);
                p_scales.push(format!("{l}2:{l}{last_row}"));
            }
        }
        sheets.push(SheetBuild {
            name: "库索引 Index".into(),
            tab_color: "CDE860".into(),
            freeze_pane: Some((2, 1)),
            auto_filter: Some(format!("A1:{}{last_row}", col_letter(ncol))),
            col_widths: widths,
            merges: Vec::new(),
            rows,
            p_scale_ranges: p_scales,
            databar_ranges: Vec::new(),
            landscape: true,
            zoom: 90,
            print_title_row1: true,
            print_area: None,
        });
    }

    // ── Sheet 3..K: Per-Cluster Sheets ──────────────────────────────────────
    let mut used_names = HashSet::from(["README".into(), "库索引 Index".into(), "基因列表 Genes".into()]);
    let cl_headers = [
        "Category",
        "Library",
        "Rank",
        "Term",
        "Overlap",
        "Genes",
        "P-value",
        "adj P-value",
        "Odds Ratio",
        "Combined",
    ];
    let cl_widths = vec![15.0, 28.0, 7.0, 58.0, 9.0, 62.0, 12.0, 12.0, 10.0, 11.0];

    for (tab_i, cl) in res.clusters.iter().enumerate() {
        let sname = sheet_safe_name(&format!("{} {}", cl.cluster_name, scope_tag), &mut used_names);
        let h_cells: Vec<_> = cl_headers
            .iter()
            .enumerate()
            .map(|(i, h)| (i + 1, CellValOwned::Str((*h).into()), ST_HEADER))
            .collect();
        let mut rows = vec![make_row(1, Some(30.0), h_cells)];
        let mut prev_lib = "";

        for (lib, cat) in &libs {
            let Some(raw_terms) = grouped[tab_i].get(lib.as_str()) else {
                continue;
            };
            let picked = pick_terms_for_library(raw_terms, request.top_n);
            for tm in picked {
                let rr = rows.len() + 1;
                let new_lib = lib.as_str() != prev_lib && !prev_lib.is_empty();
                let is_even = tm.rank.is_multiple_of(2);
                let is_top1 = tm.rank == 1;
                let gs = gene_preview_str(&tm.overlap_genes, request.include_all_overlap_genes);

                let lib_s = match (is_even, new_lib) {
                    (false, false) => ST_LIB_WHITE,
                    (true, false) => ST_LIB_ZEBRA,
                    (false, true) => ST_LIB_WHITE_RULE,
                    (true, true) => ST_LIB_ZEBRA_RULE,
                };
                let rk_s = if is_top1 {
                    if new_lib { ST_RANK1_RULE } else { ST_RANK1 }
                } else {
                    match (is_even, new_lib) {
                        (false, false) => ST_INT_CENTER_WHITE,
                        (true, false) => ST_INT_CENTER_ZEBRA,
                        (false, true) => ST_INT_CENTER_WHITE_RULE,
                        (true, true) => ST_INT_CENTER_ZEBRA_RULE,
                    }
                };
                let term_s = match (is_top1, is_even, new_lib) {
                    (true, false, false) => ST_TERM_TOP1_WHITE,
                    (true, true, false) => ST_TERM_TOP1_ZEBRA,
                    (true, false, true) => ST_TERM_TOP1_WHITE_RULE,
                    (true, true, true) => ST_TERM_TOP1_ZEBRA_RULE,
                    (false, false, false) => ST_TERM_WRAP_WHITE,
                    (false, true, false) => ST_TERM_WRAP_ZEBRA,
                    (false, false, true) => ST_TERM_WRAP_WHITE_RULE,
                    (false, true, true) => ST_TERM_WRAP_ZEBRA_RULE,
                };
                let ov_s = match (is_even, new_lib) {
                    (false, false) => ST_INT_CENTER_WHITE,
                    (true, false) => ST_INT_CENTER_ZEBRA,
                    (false, true) => ST_INT_CENTER_WHITE_RULE,
                    (true, true) => ST_INT_CENTER_ZEBRA_RULE,
                };
                let g_s = match (is_even, new_lib) {
                    (false, false) => ST_GENES_WHITE,
                    (true, false) => ST_GENES_ZEBRA,
                    (false, true) => ST_GENES_WHITE_RULE,
                    (true, true) => ST_GENES_ZEBRA_RULE,
                };
                let p_s = match (is_even, new_lib) {
                    (false, false) => ST_SCI_WHITE,
                    (true, false) => ST_SCI_ZEBRA,
                    (false, true) => ST_SCI_WHITE_RULE,
                    (true, true) => ST_SCI_ZEBRA_RULE,
                };
                let adj_s = if tm.adjusted_p_value < 0.05 {
                    match (is_even, new_lib) {
                        (false, false) => ST_SCI_SIG_WHITE,
                        (true, false) => ST_SCI_SIG_ZEBRA,
                        (false, true) => ST_SCI_SIG_WHITE_RULE,
                        (true, true) => ST_SCI_SIG_ZEBRA_RULE,
                    }
                } else {
                    p_s
                };
                let odds_s = match (is_even, new_lib) {
                    (false, false) => ST_DEC2_WHITE,
                    (true, false) => ST_DEC2_ZEBRA,
                    (false, true) => ST_DEC2_WHITE_RULE,
                    (true, true) => ST_DEC2_ZEBRA_RULE,
                };
                let comb_s = match (is_even, new_lib) {
                    (false, false) => ST_DEC1_WHITE,
                    (true, false) => ST_DEC1_ZEBRA,
                    (false, true) => ST_DEC1_WHITE_RULE,
                    (true, true) => ST_DEC1_ZEBRA_RULE,
                };

                let odds_val = if tm.odds_ratio_infinite {
                    CellValOwned::Str("Infinity".into())
                } else {
                    CellValOwned::Num(tm.odds_ratio)
                };
                let comb_val = if tm.combined_score_infinite {
                    CellValOwned::Str("Infinity".into())
                } else {
                    CellValOwned::Num(tm.combined_score)
                };

                rows.push(make_row(
                    rr,
                    Some(estimate_row_height(&tm.term_name, &gs)),
                    vec![
                        (1, CellValOwned::Str(cat.clone()), cat_style_id(cat, new_lib)),
                        (2, CellValOwned::Str(lib.clone()), lib_s),
                        (3, CellValOwned::Int(u64::from(tm.rank)), rk_s),
                        (4, CellValOwned::Str(tm.term_name.clone()), term_s),
                        (5, CellValOwned::Int(u64::from(tm.overlap_count)), ov_s),
                        (6, CellValOwned::Str(gs), g_s),
                        (7, CellValOwned::Num(tm.p_value), p_s),
                        (8, CellValOwned::Num(tm.adjusted_p_value), adj_s),
                        (9, odds_val, odds_s),
                        (10, comb_val, comb_s),
                    ],
                ));
                prev_lib = lib.as_str();
            }
        }

        let last_row = rows.len();
        let (p_scales, databars) = if last_row > 1 {
            (
                vec![format!("G2:G{last_row}"), format!("H2:H{last_row}")],
                vec![format!("J2:J{last_row}")],
            )
        } else {
            (Vec::new(), Vec::new())
        };
        sheets.push(SheetBuild {
            name: sname,
            tab_color: TAB_PALETTE[tab_i % TAB_PALETTE.len()].into(),
            freeze_pane: Some((2, 1)),
            auto_filter: Some(format!("A1:J{last_row}")),
            col_widths: cl_widths.clone(),
            merges: Vec::new(),
            rows,
            p_scale_ranges: p_scales,
            databar_ranges: databars,
            landscape: true,
            zoom: 90,
            print_title_row1: true,
            print_area: None,
        });
    }

    // ── Last Sheet: 基因列表 Genes ──────────────────────────────────────────
    {
        let ncol = res.clusters.len();
        let h_cells: Vec<_> = res
            .clusters
            .iter()
            .enumerate()
            .map(|(i, cl)| {
                (
                    i + 1,
                    CellValOwned::Str(cl.cluster_name.clone()),
                    ST_GENES_HDR_BASE + (i % 7),
                )
            })
            .collect();
        let mut rows = vec![make_row(1, Some(28.0), h_cells)];
        let max_len = res
            .clusters
            .iter()
            .map(|c| c.submitted_genes.len())
            .max()
            .unwrap_or(0);
        for i in 0..max_len {
            let rr = i + 2;
            let st = if rr.is_multiple_of(2) { ST_GENE_CELL_ZEBRA } else { ST_GENE_CELL_WHITE };
            let cells = res
                .clusters
                .iter()
                .enumerate()
                .map(|(c_idx, cl)| {
                    let v = cl
                        .submitted_genes
                        .get(i)
                        .cloned()
                        .unwrap_or_default();
                    (c_idx + 1, CellValOwned::Str(v), st)
                })
                .collect();
            rows.push(make_row(rr, None, cells));
        }
        sheets.push(SheetBuild {
            name: "基因列表 Genes".into(),
            tab_color: "8A8A8A".into(),
            freeze_pane: Some((0, 1)),
            auto_filter: None,
            col_widths: vec![18.0; ncol],
            merges: Vec::new(),
            rows,
            p_scale_ranges: Vec::new(),
            databar_ranges: Vec::new(),
            landscape: false,
            zoom: 100,
            print_title_row1: true,
            print_area: Some(format!("A1:{}{}", col_letter(ncol.max(1)), max_len + 1)),
        });
    }

    // ── Write OOXML ZIP package ─────────────────────────────────────────────
    let file = File::create(&request.target_path)
        .map_err(|e| MynxError::io(format!("创建 Excel 文件失败: {e}")))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // [Content_Types].xml
    let mut ct = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
  <Override PartName="/xl/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
"#,
    );
    for idx in 1..=sheets.len() {
        ct.push_str(&format!(
            "  <Override PartName=\"/xl/worksheets/sheet{idx}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\n"
        ));
    }
    ct.push_str("</Types>\n");

    zip.start_file("[Content_Types].xml", opts).map_err(zip_err)?;
    zip.write_all(ct.as_bytes()).map_err(io_err)?;

    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>
"#;
    zip.start_file("_rels/.rels", opts).map_err(zip_err)?;
    zip.write_all(root_rels.as_bytes()).map_err(io_err)?;

    let mut wb_xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
"#,
    );
    let mut wb_rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
"#,
    );
    for (idx, s) in sheets.iter().enumerate() {
        let sid = idx + 1;
        wb_xml.push_str(&format!(
            "    <sheet name=\"{}\" sheetId=\"{sid}\" r:id=\"rId{sid}\"/>\n",
            xml_esc(&s.name)
        ));
        wb_rels.push_str(&format!(
            "  <Relationship Id=\"rId{sid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{sid}.xml\"/>\n"
        ));
    }
    let styles_rid = sheets.len() + 1;
    let theme_rid = sheets.len() + 2;
    wb_xml.push_str("  </sheets>\n</workbook>\n");
    wb_rels.push_str(&format!(
        "  <Relationship Id=\"rId{styles_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\n  <Relationship Id=\"rId{theme_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/>\n</Relationships>\n"
    ));

    zip.start_file("xl/workbook.xml", opts).map_err(zip_err)?;
    zip.write_all(wb_xml.as_bytes()).map_err(io_err)?;

    zip.start_file("xl/_rels/workbook.xml.rels", opts)
        .map_err(zip_err)?;
    zip.write_all(wb_rels.as_bytes()).map_err(io_err)?;

    zip.start_file("xl/styles.xml", opts).map_err(zip_err)?;
    zip.write_all(build_styles_xml().as_bytes())
        .map_err(io_err)?;

    zip.start_file("xl/theme/theme1.xml", opts)
        .map_err(zip_err)?;
    zip.write_all(build_theme_xml().as_bytes())
        .map_err(io_err)?;

    for (idx, sheet) in sheets.iter().enumerate() {
        let sid = idx + 1;
        zip.start_file(format!("xl/worksheets/sheet{sid}.xml"), opts)
            .map_err(zip_err)?;
        zip.write_all(render_sheet_xml(sheet).as_bytes())
            .map_err(io_err)?;
    }

    zip.finish().map_err(zip_err)?;
    Ok(())
}

fn zip_err(e: zip::result::ZipError) -> MynxError {
    MynxError::io(format!("生成 Excel ZIP 失败: {e}"))
}

fn io_err(e: std::io::Error) -> MynxError {
    MynxError::io(format!("写入 Excel 文件失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mynx_contracts::enrichr::{EnrichrClusterResult, EnrichrPortal, EnrichrTermResult};
    use mynx_contracts::rnaseq::RunStatus;
    use mynx_contracts::WIRE_VERSION;

    #[test]
    fn writes_styled_xlsx_and_supports_all_or_top_n() {
        let dir = std::env::temp_dir().join(format!("mynx_xlsx_test_{}", today_iso()));
        fs::create_dir_all(&dir).unwrap();
        let out_top = dir.join("top1.xlsx");
        let out_all = dir.join("all.xlsx");

        let mk_term = |rk: u32, name: &str| EnrichrTermResult {
            library: "KEGG_2021_Human".into(),
            rank: rk,
            term_name: name.into(),
            p_value: 1e-4 * f64::from(rk),
            adjusted_p_value: 5e-3 * f64::from(rk),
            odds_ratio: 20.0 / f64::from(rk),
            odds_ratio_infinite: false,
            combined_score: 100.0 / f64::from(rk),
            combined_score_infinite: false,
            overlap_count: 2,
            term_size: None,
            overlap_genes: vec!["TP53".into(), "MYC".into()],
            old_p_value: 0.0,
            old_adjusted_p_value: 0.0,
            gene_ratio: 0.5,
        };

        let result = EnrichrRunResult {
            v: WIRE_VERSION,
            task_id: 1,
            status: RunStatus::Done,
            portal: EnrichrPortal::Enrichr,
            libraries: vec!["KEGG_2021_Human".into()],
            used_background: false,
            background_id: None,
            background_gene_count: 0,
            clusters: vec![EnrichrClusterResult {
                cluster_id: "c1".into(),
                cluster_name: "C1".into(),
                input_gene_count: 4,
                submitted_genes: vec!["TP53".into(), "MYC".into()],
                user_list_id: Some(123),
                short_id: None,
                share_url: None,
                used_background: false,
                terms: vec![
                    mk_term(1, "p53 signaling pathway"),
                    mk_term(2, "Cell cycle"),
                    mk_term(3, "Apoptosis"),
                ],
            }],
            saved_dir: None,
            created_at_ms: 0,
            error: None,
            max_terms_per_library: 0,
            source_label: Some("heatmap_overall_matrix.csv".into()),
            cache_key: None,
            cache_hits: 0,
        };

        let mut cats = HashMap::new();
        cats.insert("KEGG_2021_Human".into(), "Pathways".into());

        write_enrichr_xlsx(&EnrichrXlsxExportRequest {
            v: WIRE_VERSION,
            target_path: out_top.to_string_lossy().into_owned(),
            top_n: 1,
            include_all_overlap_genes: false,
            result: result.clone(),
            categories: cats.clone(),
        })
        .unwrap();

        write_enrichr_xlsx(&EnrichrXlsxExportRequest {
            v: WIRE_VERSION,
            target_path: out_all.to_string_lossy().into_owned(),
            top_n: 0,
            include_all_overlap_genes: true,
            result,
            categories: cats,
        })
        .unwrap();

        // Read back with calamine to verify valid OOXML sheets!
        use calamine::{open_workbook, Reader, Xlsx};
        let wb_top: Xlsx<_> = open_workbook(&out_top).unwrap();
        let names_top = wb_top.sheet_names().to_vec();
        assert_eq!(names_top, vec!["README", "库索引 Index", "C1 Top1", "基因列表 Genes"]);
        let mut wb_all: Xlsx<_> = open_workbook(&out_all).unwrap();
        assert_eq!(wb_all.sheet_names(), vec!["README", "库索引 Index", "C1 All", "基因列表 Genes"]);
        let range = wb_all.worksheet_range("C1 All").unwrap();
        assert_eq!(range.height(), 4); // header + 3 terms

        let _ = fs::remove_dir_all(&dir);
    }
}
