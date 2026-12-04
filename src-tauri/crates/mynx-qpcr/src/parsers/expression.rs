use super::table::{read_table_matching, Rows};
use mynx_contracts::{
    qpcr::{PatchValue, PlotExpressionData, PlotExpressionRow, SheetPatch},
    task::MynxError,
};
use std::collections::HashSet;

struct Columns {
    gene: usize,
    group: usize,
    average: Option<usize>,
    stdev: Option<usize>,
    repeats: Vec<usize>,
}

fn header(rows: &Rows) -> Option<(usize, Columns)> {
    rows.iter().take(80).enumerate().find_map(|(index, row)| {
        let names: Vec<_> = row.iter().map(|name| name.trim().to_lowercase()).collect();
        let find = |aliases: &[&str]| {
            names
                .iter()
                .position(|name| aliases.contains(&name.as_str()))
        };
        let repeats: Vec<_> = names
            .iter()
            .enumerate()
            .filter_map(|(i, name)| {
                name.strip_prefix("repeat")
                    .and_then(|suffix| suffix.parse::<u32>().ok())
                    .filter(|number| *number > 0)
                    .map(|_| i)
            })
            .collect();
        let average = find(&["average", "mean", "均值"]);
        let stdev = find(&["stdev", "sd", "标准差"]);
        if average.is_none() && repeats.is_empty() {
            return None;
        }
        Some((
            index,
            Columns {
                gene: find(&["gene", "基因"])?,
                group: find(&["group_name", "group", "分组"])?,
                average,
                stdev,
                repeats,
            },
        ))
    })
}

fn normalize(
    rows: Rows,
    sheet: String,
    sheets: Vec<String>,
    strict: bool,
) -> Result<PlotExpressionData, MynxError> {
    let (start, cols) = header(&rows).ok_or_else(|| {
        MynxError::validation(
            "找不到绘图表头。请提供 Gene、Group_Name，以及 Average 或 Repeat1..n。",
        )
    })?;
    let mut output = Vec::new();
    let mut seen = HashSet::new();
    for (index, row) in rows.iter().enumerate().skip(start + 1) {
        let cell = |col: usize| row.get(col).map_or("", String::as_str);
        let gene = cell(cols.gene);
        let group = cell(cols.group);
        if row.iter().all(|value| value.trim().is_empty())
            || (!strict && (gene.is_empty() || group.is_empty()))
        {
            continue;
        }
        let invalid =
            |column: &str| MynxError::validation(format!("第 {} 行的 {column} 无效。", index + 1));
        if gene.trim().is_empty() || group.trim().is_empty() {
            return Err(invalid("Gene / Group_Name"));
        }
        let parse = |col: usize| -> Result<Option<f64>, MynxError> {
            let value = cell(col).trim();
            if value.is_empty()
                || value.eq_ignore_ascii_case("NA")
                || value.eq_ignore_ascii_case("N/A")
            {
                return Ok(None);
            }
            match value.parse::<f64>() {
                Ok(number) if number.is_finite() && number >= 0.0 => Ok(Some(number)),
                _ => Err(invalid(&rows[start][col])),
            }
        };
        let repeats = cols
            .repeats
            .iter()
            .map(|&col| parse(col))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let mut mean = 0.0;
        let mut m2 = 0.0;
        for (i, &value) in repeats.iter().enumerate() {
            let delta = value - mean;
            mean += delta / (i + 1) as f64;
            m2 += delta * (value - mean);
        }
        let average = cols
            .average
            .map(parse)
            .transpose()?
            .flatten()
            .or_else(|| (!repeats.is_empty()).then_some(mean));
        let Some(average) = average else {
            if strict {
                return Err(invalid("Average / Repeat1..n"));
            }
            continue;
        };
        let stdev = cols
            .stdev
            .map(parse)
            .transpose()?
            .flatten()
            .or_else(|| (repeats.len() > 1).then(|| (m2 / (repeats.len() - 1) as f64).sqrt()));
        if stdev.is_some_and(|sd| !sd.is_finite() || !(average + sd).is_finite()) {
            return Err(invalid("Stdev / Repeat1..n"));
        }
        if !seen.insert((gene, group)) {
            return Err(MynxError::validation(format!(
                "第 {} 行的 Gene / Group_Name 组合重复。",
                index + 1
            )));
        }
        output.push(PlotExpressionRow {
            gene: gene.into(),
            group: group.into(),
            average,
            stdev,
            repeats,
        });
    }
    if output.is_empty() {
        return Err(MynxError::validation("没有可用于绘图的表达量数据。"));
    }
    Ok(PlotExpressionData {
        sheet,
        sheets,
        rows: output,
    })
}

pub fn import_expression(path: &str, sheet: Option<&str>) -> Result<PlotExpressionData, MynxError> {
    let table = read_table_matching(path, sheet.filter(|s| !s.is_empty()), |table| {
        header(&table.rows).is_some()
    })?;
    let strict = !matches!(
        table.sheet.as_str(),
        "Summary_All_Genes" | "Best-Replicates" | "Outlier-Removed"
    );
    normalize(table.rows, table.sheet, table.sheets, strict)
}

pub fn patch_expression(sheet: SheetPatch) -> Result<PlotExpressionData, MynxError> {
    let strict = sheet.name != "Summary_All_Genes";
    let rows = sheet
        .rows
        .into_iter()
        .map(|row| {
            row.cells
                .into_iter()
                .map(|cell| match cell.value {
                    PatchValue::Empty => String::new(),
                    PatchValue::Text(value) => value,
                    PatchValue::Num(value) => value.to_string(),
                })
                .collect()
        })
        .collect();
    normalize(rows, sheet.name.clone(), vec![sheet.name], strict)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyze(table: &[&[&str]]) -> Result<PlotExpressionData, MynxError> {
        let rows = table
            .iter()
            .map(|row| row.iter().map(|value| value.to_string()).collect())
            .collect();
        normalize(rows, "Expression".into(), vec!["Expression".into()], true)
    }

    #[test]
    fn fills_missing_summaries_with_sample_sd_and_keeps_names() {
        let data = analyze(&[
            &["Gene", "Group_Name", "Repeat1", "Repeat2", "Repeat3"],
            &["  gene ", "A+B", "2", "", "4"],
            &["  gene ", "other", "7", "", ""],
        ])
        .unwrap();
        assert_eq!(data.rows[0].gene, "  gene ");
        assert_eq!(data.rows[0].group, "A+B");
        assert_eq!(data.rows[0].average, 3.0);
        assert_eq!(data.rows[0].stdev, Some(2.0_f64.sqrt()));
        assert_eq!(data.rows[1].stdev, None);
    }

    #[test]
    fn imports_bom_csv_with_quoted_group_and_gaps() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("表达量.csv");
        std::fs::write(
            &path,
            "\u{feff}Gene,Group_Name,Repeat1,Repeat2,Repeat3\r\nGENE_A,\"E6,+FGF2\",2,,4\r\n",
        )
        .unwrap();
        let data = import_expression(path.to_str().unwrap(), None).unwrap();
        assert_eq!(data.rows[0].group, "E6,+FGF2");
        assert_eq!(data.rows[0].average, 3.0);
        assert_eq!(data.rows[0].stdev, Some(2.0_f64.sqrt()));
    }

    #[test]
    fn preserves_supplied_summaries_and_rejects_ambiguous_group_rows() {
        let header = &["Gene", "Group_Name", "Average", "Stdev"];
        let row = &["Gene", "Group", "3", "0.5"];
        let data = analyze(&[header, row]).unwrap();
        assert!(data.rows[0].repeats.is_empty());
        assert_eq!(data.rows[0].stdev, Some(0.5));
        assert!(analyze(&[header, row, row]).is_err());
        assert!(analyze(&[header, &["Gene", "Group", "Infinity", "0.5"]]).is_err());
    }
}
