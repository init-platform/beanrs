//! Showing a [`Table`] as aligned text or as CSV.

use super::value::Value;
use super::Table;

/// Lines of a cell; an inventory shows one position per line.
fn cell_lines(v: &Value) -> Vec<String> {
    match v {
        Value::Inventory(i) if !i.is_empty() => {
            i.positions().iter().map(|p| p.to_string()).collect()
        }
        other => vec![other.to_string()],
    }
}

/// An aligned text table: a header, a rule, then the rows. Numbers, amounts
/// and positions are aligned to the right.
pub fn to_text(table: &Table) -> String {
    let n = table.columns.len();
    let cells: Vec<Vec<Vec<String>>> = table
        .rows
        .iter()
        .map(|r| r.iter().map(cell_lines).collect())
        .collect();
    let mut widths: Vec<usize> = table.columns.iter().map(|c| c.chars().count()).collect();
    for row in &cells {
        for (i, lines) in row.iter().enumerate() {
            for l in lines {
                widths[i] = widths[i].max(l.chars().count());
            }
        }
    }
    let right: Vec<bool> = (0..n)
        .map(|i| {
            table
                .rows
                .iter()
                .find(|r| r[i] != Value::Null)
                .is_some_and(|r| r[i].is_numeric())
        })
        .collect();
    let pad = |text: &str, i: usize| {
        let fill = " ".repeat(widths[i] - text.chars().count());
        if right[i] {
            format!("{fill}{text}")
        } else {
            format!("{text}{fill}")
        }
    };
    let mut out = Vec::new();
    let header: Vec<String> = table
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| pad(c, i))
        .collect();
    out.push(header.join("  "));
    let rule: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
    out.push(rule.join("  "));
    for row in &cells {
        let height = row.iter().map(Vec::len).max().unwrap_or(1);
        for k in 0..height {
            let parts: Vec<String> = row
                .iter()
                .enumerate()
                .map(|(i, lines)| pad(lines.get(k).map_or("", String::as_str), i))
                .collect();
            out.push(parts.join("  "));
        }
    }
    let lines: Vec<String> = out.iter().map(|l| l.trim_end().to_owned()).collect();
    lines.join("\n") + "\n"
}

/// CSV with a header line; fields are quoted when needed.
pub fn to_csv(table: &Table) -> String {
    let field = |s: &str| {
        if s.contains([',', '"', '\n']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_owned()
        }
    };
    let mut out = String::new();
    let header: Vec<String> = table.columns.iter().map(|c| field(c)).collect();
    out.push_str(&header.join(","));
    out.push('\n');
    for row in &table.rows {
        let parts: Vec<String> = row.iter().map(|v| field(&v.to_string())).collect();
        out.push_str(&parts.join(","));
        out.push('\n');
    }
    out
}
