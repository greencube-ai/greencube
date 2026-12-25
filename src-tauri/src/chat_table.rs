//! Tables stand in the chat itself, as Markdown. One written as a card is turned into one, and in either every row gets
//! as many cells as there are headings: the screen leaves out what stands past them.

use crate::table_card::{holds, only_commas, put_right};
use serde_json::{json, Value};
use std::ops::Range;

const OPEN: &str = "<greencube_artifact>";
const CLOSE: &str = "</greencube_artifact>";

/// A table card as Markdown, its title above it in bold. None for any other card.
pub fn as_markdown(card: &Value) -> Option<String> {
    if card["type"] != "table" {
        return None;
    }
    let cell = |v: &Value| v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, str::to_string).replace('|', "\\|").replace('\n', " ");
    let line = |cells: &[Value]| format!("| {} |", cells.iter().map(cell).collect::<Vec<_>>().join(" | "));
    let columns = card["columns"].as_array()?;
    let mut lines = Vec::new();
    let title = cell(&card["title"]);
    if !title.trim().is_empty() {
        lines.extend([format!("**{}**", title.trim()), String::new()]);
    }
    lines.push(line(columns));
    lines.push(format!("|{}", " --- |".repeat(columns.len())));
    for row in card["rows"].as_array()? {
        lines.push(line(row.as_array()?));
    }
    // A table that follows it (the F2 square under the F1).
    if let Some(then) = card.get("then").and_then(as_markdown) {
        lines.extend([String::new(), then]);
    }
    Some(lines.join("\n"))
}

/// Every table of a text, cards and Markdown alike, put right where code can.
pub fn tables(text: &str) -> Vec<Value> {
    found(text).into_iter().map(|table| table.card).collect()
}

/// The text with its table cards as Markdown and the rows of its tables put right, or None when it stays as it is. A
/// table code cannot put right is left for the engine to write again; `at_last`, it gets a heading for every cell, so
/// nothing of it is lost.
pub fn in_the_chat(text: &str, at_last: bool) -> Option<String> {
    let untagged = untagged(text);
    let text = untagged.as_deref().unwrap_or(text);
    let mut out = text.to_string();
    let mut changed = untagged.is_some();
    for table in found(text).into_iter().rev() {
        let mut card = table.card;
        let whole = holds(&card);
        if !whole && at_last {
            widen(&mut card);
        }
        let new = if (whole && !table.as_it_should_be) || (!whole && at_last) { as_markdown(&card) } else { None };
        if new.is_some() || (table.as_it_should_be && !stands_alone(text, &table.at)) {
            out = put(&out, &table.at, new.as_deref());
            changed = true;
        }
    }
    changed.then_some(out)
}

/// The text with its only table replaced by another, or the new table alone when the text has none or several.
pub fn replaced(text: &str, new: &str) -> String {
    match found(text).as_slice() {
        [only] => put(text, &only.at, Some(new)),
        _ => new.to_string(),
    }
}

/// What stands before the text's only table, and a new one in its place: what was said under the old one goes with it.
pub fn with_a_new_table(text: &str, new: &str) -> String {
    match found(text).as_slice() {
        [only] => put(&text[..only.at.end], &only.at, Some(new)),
        _ => new.to_string(),
    }
}

/// The text with the first code box that holds a table opened, or None when no box holds one.
pub fn out_of_its_box(text: &str) -> Option<String> {
    let mut boxes = text.match_indices("```").map(|(at, _)| at);
    while let (Some(open), Some(close)) = (boxes.next(), boxes.next()) {
        let body = open + text[open..close].find('\n')? + 1;
        if !in_text(text, body..close).is_empty() {
            return Some(format!("{}{}{}", &text[..open], text[body..close].trim_end(), &text[close + 3..]));
        }
    }
    None
}

/// How much of a text is its tables, 0 to 1.
pub fn share_of(text: &str) -> f32 {
    found(text).iter().map(|table| table.at.len()).sum::<usize>() as f32 / text.trim().len().max(1) as f32
}

/// A text without our card tag around what is Markdown and no card: E2B put a table inside it.
fn untagged(text: &str) -> Option<String> {
    let open = text.find(OPEN)?;
    let body = open + OPEN.len();
    let close = body + text[body..].find(CLOSE)?;
    let after = close + CLOSE.len();
    let rest = untagged(&text[after..]);
    if text[body..close].trim_start().starts_with('{') || in_text(text, body..close).is_empty() {
        return rest.map(|rest| format!("{}{rest}", &text[..after]));
    }
    // On lines of its own, or it is no table.
    let parts = [&text[..open], &text[body..close], rest.as_deref().unwrap_or(&text[after..])];
    Some(parts.map(str::trim).into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n"))
}

/// Whether empty lines, or nothing, stand before and after: a line straight under a table is one more row on the screen.
fn stands_alone(text: &str, at: &Range<usize>) -> bool {
    let (before, after) = (&text[..at.start], &text[at.end..]);
    let empty_line = |between: &str| between.matches('\n').count() >= 2;
    (before.trim().is_empty() || empty_line(&before[before.trim_end().len()..])) && (after.trim().is_empty() || empty_line(&after[..after.len() - after.trim_start().len()]))
}

/// The text with a new table, or the one it has, on lines of its own, as far in as the old one stood (in a list).
fn put(text: &str, at: &Range<usize>, new: Option<&str>) -> String {
    let line = text[..at.start].rfind('\n').map_or(0, |end| end + 1);
    let start = if text[line..at.start].trim().is_empty() { line } else { at.start };
    let old = &text[start..at.end];
    let indent = &old[..old.len() - old.trim_start_matches([' ', '\t']).len()];
    let table = match new {
        Some(new) => new.lines().map(|line| if line.is_empty() { String::new() } else { format!("{indent}{line}") }).collect::<Vec<_>>().join("\n"),
        None => old.to_string(),
    };
    let (before, after) = (text[..start].trim_end(), &text[at.end..]);
    let before = if before.is_empty() { String::new() } else { format!("{before}\n\n") };
    let blank = after.len() - after.trim_start().len();
    let after = match after[blank..].is_empty() {
        true => after.to_string(),
        // The next line keeps its own indent.
        false => format!("\n\n{}", &after[after[..blank].rfind('\n').map_or(blank, |end| end + 1)..]),
    };
    format!("{before}{table}{after}")
}

struct Table {
    at: Range<usize>,
    card: Value,
    /// Markdown that needs no change.
    as_it_should_be: bool,
}

fn found(text: &str) -> Vec<Table> {
    let mut tables = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find(OPEN).map(|at| from + at) {
        tables.extend(in_text(text, from..open));
        let body = open + OPEN.len();
        let Some(close) = text[body..].find(CLOSE).map(|at| body + at) else { return tables };
        from = close + CLOSE.len();
        let json = text[body..close].trim();
        if let Some(card) = serde_json::from_str::<Value>(json).ok().filter(|card| card["type"] == "table") {
            let card = put_right(&card, json).unwrap_or(card);
            tables.push(Table { at: open..from, card, as_it_should_be: false });
        } else if !json.starts_with('{') {
            tables.extend(in_text(text, body..close));
        }
    }
    tables.extend(in_text(text, from..text.len()));
    tables
}

/// The Markdown tables of a stretch of text, code boxes left out.
fn in_text(text: &str, range: Range<usize>) -> Vec<Table> {
    let mut lines = Vec::new();
    let mut at = range.start;
    let mut fence: Option<&str> = None;
    for line in text[range].split('\n') {
        let start = line.trim_start();
        let mark = ["```", "~~~"].into_iter().find(|mark| start.starts_with(mark));
        let in_code = fence.is_some() || mark.is_some();
        match fence {
            Some(open) if mark == Some(open) => fence = None,
            None => fence = mark,
            _ => {}
        }
        lines.push((at..at + line.trim_end().len(), !in_code && start.contains('|')));
        at += line.len() + 1;
    }
    let mut tables = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        let (head, rule) = (&text[lines[i].0.clone()], &text[lines[i + 1].0.clone()]);
        let is_rule = rule.contains('-') && rule.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'));
        // "Who | Food" over "--- | ---" is a table too; without bars at its sides the two have to match.
        let is_head = head.trim_start().starts_with('|') || cells(head, false).len() == cells(rule, false).len();
        if !lines[i].1 || !lines[i + 1].1 || !is_rule || !is_head {
            i += 1;
            continue;
        }
        let end = i + lines[i..].iter().take_while(|(_, of_a_table)| *of_a_table).count();
        let written: Vec<&str> = lines[i..end].iter().map(|(at, _)| &text[at.clone()]).collect();
        let (card, as_it_should_be) = read(&written);
        tables.push(Table { at: lines[i].0.start..lines[end - 1].0.end, card, as_it_should_be });
        i = end;
    }
    tables
}

/// A Markdown table's lines as a card, and whether they can stay as they are.
fn read(lines: &[&str]) -> (Value, bool) {
    let columns = cells(lines[0], false);
    let width = columns.len();
    // The screen takes a line under the headings with dashes in every cell, or shows the table as bars and text.
    let dashes = |cell: &String| {
        let cell = cell.strip_prefix(':').unwrap_or(cell);
        let cell = cell.strip_suffix(':').unwrap_or(cell);
        !cell.is_empty() && cell.chars().all(|c| c == '-')
    };
    let rule = cells(lines[1], false);
    let mut as_it_should_be = rule.len() == width && rule.iter().all(dashes);
    let mut rows: Vec<Vec<String>> = Vec::new();
    for line in &lines[2..] {
        let mut row = cells(line, false);
        if row.len() > width {
            // A bar inside code or a formula closes no cell.
            row = Some(cells(line, true)).filter(|cells| cells.len() == width).unwrap_or(row);
            as_it_should_be = false;
        }
        rows.push(row);
    }
    // A comparison whose rows all begin with a name no heading was written for keeps them; a row with too few cells
    // ends in empty ones, one with several rows in it is cut into them.
    let named = rows.iter().all(|row| row.len() == width + 1 && row.last().is_some_and(|cell| !cell.is_empty()));
    if !named {
        rows = rows.into_iter().flat_map(|row| fitted(row, width)).collect();
        // A few rows with a cell too many: the last cell takes what is over. The table is not written again for them.
        let too_long = rows.iter().filter(|row| row.len() > width).count();
        if width > 0 && too_long * 2 < rows.len() {
            for row in rows.iter_mut().filter(|row| row.len() > width) {
                let last = row.split_off(width - 1);
                row.push(last.join(" | "));
            }
        }
    }
    let written = rows.len();
    rows.retain(|row| !only_commas(&json!(row)));
    as_it_should_be &= rows.len() == written;
    let card = json!({ "type": "table", "title": "", "columns": columns, "rows": rows });
    (put_right(&card, "").filter(|_| named).unwrap_or(card), as_it_should_be)
}

fn fitted(mut row: Vec<String>, width: usize) -> Vec<Vec<String>> {
    while row.len() > width && row.last().is_some_and(String::is_empty) {
        row.pop();
    }
    if row.len() < width {
        row.resize(width, String::new());
    }
    if width >= 2 && row.len() % width == 0 {
        return row.chunks(width).map(<[String]>::to_vec).collect();
    }
    vec![row]
}

/// The cells of a line. `\|` is a bar in the text; so is, when `bars_in_code`, one between backticks or dollar signs.
fn cells(line: &str, bars_in_code: bool) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut cells = vec![String::new()];
    let mut inside: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let cell = cells.last_mut().expect("one cell at least");
        match c {
            '\\' if chars.peek() == Some(&'|') => cell.extend(chars.next()),
            '|' if inside.is_none() => cells.push(String::new()),
            // A price ("$5") opens no formula.
            '`' | '$' if bars_in_code && (inside == Some(c) || (inside.is_none() && !(c == '$' && chars.peek().is_some_and(char::is_ascii_digit)))) => {
                inside = if inside.is_some() { None } else { Some(c) };
                cell.push(c);
            }
            _ => cell.push(c),
        }
    }
    // The bar that closes the line.
    if cells.len() > 1 && cells.last().is_some_and(|cell| cell.trim().is_empty()) {
        cells.pop();
    }
    cells.into_iter().map(|cell| cell.trim().to_string()).collect()
}

/// A heading for every cell and a cell for every heading.
fn widen(card: &mut Value) {
    let rows: Vec<Vec<Value>> = card["rows"]
        .as_array()
        .map(|rows| rows.iter().map(|row| row.as_array().cloned().or_else(|| row.as_object().map(|cells| cells.values().cloned().collect())).unwrap_or_else(|| vec![row.clone()])).collect())
        .unwrap_or_default();
    let mut columns = card["columns"].as_array().cloned().unwrap_or_default();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0).max(columns.len());
    columns.resize(width, Value::from(""));
    card["columns"] = Value::from(columns);
    card["rows"] = rows
        .into_iter()
        .map(|mut row| {
            row.resize(width, Value::from(""));
            Value::from(row)
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_card_stands_in_the_chat() {
        let reply = r#"Here it is.

<greencube_artifact>{"type":"table","title":"Shelves","columns":["Shelf","Holds"],"rows":[["Top","a|b"],["Low",7]]}</greencube_artifact>

Anything else?"#;
        assert_eq!(
            in_the_chat(reply, false).unwrap(),
            "Here it is.\n\n**Shelves**\n\n| Shelf | Holds |\n| --- | --- |\n| Top | a\\|b |\n| Low | 7 |\n\nAnything else?"
        );
        // Markdown in the card's tag.
        assert_eq!(in_the_chat("<greencube_artifact>| A | B |\n|---|---|\n| 1 | 2 |</greencube_artifact> Done.", false).unwrap(), "| A | B |\n|---|---|\n| 1 | 2 |\n\nDone.");
        let quiz = r#"<greencube_artifact>{"type":"quiz","title":"T","questions":[]}</greencube_artifact>"#;
        assert_eq!(in_the_chat(quiz, true), None);
    }

    #[test]
    fn a_good_table_and_one_in_a_code_box_stay_as_written() {
        let good = "Look:\n\n| A | B |\n|:--|--:|\n| 1 | 2 |\n| x \\| y | |\n\nDone.";
        assert_eq!(in_the_chat(good, true), None);
        assert_eq!(tables(good)[0]["rows"], json!([["1", "2"], ["x | y", ""]]));
        let code = "```md\n| A | B |\n|---|---|\n| 1 | 2 | 3 |\n```";
        assert!(tables(code).is_empty() && in_the_chat(code, true).is_none());
        assert_eq!(out_of_its_box(&format!("Here:\n\n{code}\n\nDone.")).unwrap(), "Here:\n\n| A | B |\n|---|---|\n| 1 | 2 | 3 |\n\nDone.");
        assert_eq!(out_of_its_box("```sh\nls | wc\n```"), None);
        assert!(tables("a | b\nno table").is_empty());
    }

    #[test]
    fn no_cell_is_left_out() {
        let rows = |table: &str| tables(&format!("| A | B |\n|---|---|\n{table}"))[0]["rows"].clone();
        assert_eq!(rows("| 1 | 2 | |"), json!([["1", "2"]]));
        assert_eq!(rows("| 1 | 2 | 3 | 4 |\n| 5 | 6 |"), json!([["1", "2"], ["3", "4"], ["5", "6"]]));
        assert_eq!(rows("| $5 | $6 | $7 | $8 |"), json!([["$5", "$6"], ["$7", "$8"]]));
        assert_eq!(rows("| or | `p || q` |\n| size | $|x|$ |"), json!([["or", "`p || q`"], ["size", "$|x|$"]]));
        // Names with no heading of their own.
        let named = in_the_chat("| Bus | Tram |\n|---|---|\n| Price | 2 | 3 |\n| Speed | slow | quick |", false).unwrap();
        assert!(named.starts_with("|  | Bus | Tram |\n| --- | --- | --- |\n| Price | 2 | 3 |"), "{named}");
        // A row of commas is no row; one of empty cells is there to be filled in.
        assert_eq!(rows("| 1 | 2 |\n| , | , |\n| | |"), json!([["1", "2"], ["", ""]]));
        assert!(!holds(&json!({"type": "table", "columns": ["A", "B"], "rows": [[",", ","]]})) && !holds(&tables("| A | B |\n|---|---|\n| , | , |")[0]));
        // A row with a cell too many among good ones is put right here.
        assert_eq!(rows("| 1 | 2 | 3 |\n| 4 | 5 |\n| 6 | 7 |"), json!([["1", "2 | 3"], ["4", "5"], ["6", "7"]]));
        // One cell too many in half of the rows: first left for the engine, at last given a heading.
        let odd = "| A | B |\n|---|---|\n| 1 | 2 | 3 |\n| 4 | 5 |";
        assert_eq!(in_the_chat(odd, false), None);
        assert!(!holds(&tables(odd)[0]));
        assert_eq!(in_the_chat(odd, true).unwrap(), "| A | B |  |\n| --- | --- | --- |\n| 1 | 2 | 3 |\n| 4 | 5 |  |");
    }

    #[test]
    fn the_text_around_a_table_is_no_row_of_it() {
        let table = "| A | B |\n|:--|---|\n| 1 | 2 |";
        assert_eq!(in_the_chat(&format!("Look:\n{table}\nEnjoy."), false).unwrap(), format!("Look:\n\n{table}\n\nEnjoy."));
        assert_eq!(in_the_chat(&format!("1. Food\n\n   {}\n2. Drink", table.replace('\n', "\n   ")), false).unwrap(), format!("1. Food\n\n   {}\n\n2. Drink", table.replace('\n', "\n   ")));
        let card = r#"Here: <greencube_artifact>{"type":"table","title":"","columns":["A","B"],"rows":[["1","2"]]}</greencube_artifact>
Enjoy."#;
        assert_eq!(in_the_chat(card, false).unwrap(), "Here:\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\nEnjoy.");
    }

    #[test]
    fn a_table_without_bars_at_its_sides_is_one() {
        assert_eq!(tables("A | B\n--- | ---\n1 | 2\n3 |\n\nDone.")[0]["rows"], json!([["1", "2"], ["3", ""]]));
        assert!(tables("this | that, he said\n---\nmore").is_empty() && tables("a | b | c\n--- | ---\n1 | 2").is_empty());
    }

    #[test]
    fn a_rule_the_screen_does_not_take_is_written_again() {
        for rule in ["|:--|:|", "|---| |", "|--:|- -|"] {
            assert_eq!(in_the_chat(&format!("| A | B |\n{rule}\n| 1 | 2 |"), false).unwrap(), "| A | B |\n| --- | --- |\n| 1 | 2 |", "{rule}");
        }
        assert_eq!(in_the_chat("| A | B |\n|:-:|-|\n| 1 | 2 |", true), None);
        assert_eq!(in_the_chat("| A | B |\n|---|\n| 1 | 2 |", false).unwrap(), "| A | B |\n| --- | --- |\n| 1 | 2 |");
    }

    #[test]
    fn a_table_written_again_takes_the_place_of_the_only_one() {
        let one = "Before.\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\nAfter.";
        assert_eq!(replaced(one, "NEW"), "Before.\n\nNEW\n\nAfter.");
        let list = "1. Food\n   | A | B |\n   |---|---|\n   | 1 | 2 |\n2. Drink";
        assert_eq!(replaced(list, "**T**\n\n| N |"), "1. Food\n\n   **T**\n\n   | N |\n\n2. Drink");
        assert_eq!(replaced("1. one\n2. two", "NEW"), "NEW");
        assert_eq!(with_a_new_table(one, "NEW"), "Before.\n\nNEW");
    }
}
