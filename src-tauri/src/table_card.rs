//! What makes a table card a table: every row a list with one cell for each column. A card with "rows" that were
//! anything else was shown as headings over nothing, or as one row and commas, and called finished.

use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

/// Whether the table can be shown as it is.
pub fn holds(card: &Value) -> bool {
    let width = card["columns"].as_array().map_or(0, Vec::len);
    let whole = |row: &Value| row.as_array().is_some_and(|cells| cells.len() == width && cells.iter().all(|cell| !cell.is_array() && !cell.is_object()));
    width > 0 && card["rows"].as_array().is_some_and(|rows| !rows.is_empty() && rows.iter().all(whole))
}

/// The rows of a table card put right, when code can: rows run together, rows closed with empty cells, rows of commas
/// (Qwen 4B wrote its eighteen cells in one row and then four rows of ","), and rows written with a name for every cell.
/// None for a table that needs nothing or whose cells do not fill whole rows. `body` is the card as the engine wrote it.
pub fn rows_put_right(card: &Value, body: &str) -> Option<Value> {
    let width = card["columns"].as_array()?.len();
    let rows = card["rows"].as_array()?;
    if width < 2 || rows.is_empty() {
        return None;
    }
    if rows.iter().any(Value::is_object) {
        return named_cells(body).map(Value::from);
    }
    let commas = |row: &Value| row.as_array().is_some_and(|cells| cells.iter().all(is_blank) && cells.iter().any(|cell| cell != ""));
    let misshapen = |rows: &[&Value]| rows.iter().any(|row| row.as_array().is_none_or(|cells| cells.len() != width));
    let kept: Vec<&Value> = rows.iter().filter(|row| !commas(row)).collect();
    if kept.is_empty() || !misshapen(&kept) {
        return (!kept.is_empty() && kept.len() < rows.len()).then(|| kept.into_iter().cloned().collect());
    }
    let lists: Option<Vec<Vec<Value>>> = kept.iter().map(|row| row.as_array().cloned()).collect();
    let every: Vec<Value> = kept.iter().flat_map(|row| row.as_array().cloned().unwrap_or_else(|| vec![(*row).clone()])).collect();
    // Rows run together with empty cells between them, '["Purpose","Growth","Gametes","","Divisions",…]' (E4B, mitosis,
    // 2026-10-26), two at a time with one at the end, or one closing every row.
    let cells = lists
        .and_then(|lists| rows_cut_to_width(&lists, width, is_blank))
        .map(|rows| rows.concat())
        .or_else(|| cells_between_gaps(&every, width, is_blank))
        .unwrap_or(every);
    (!cells.is_empty() && cells.len() % width == 0).then(|| cells.chunks(width).map(|row| Value::from(row.to_vec())).collect())
}

/// An empty cell, or one that holds only commas.
fn is_blank(cell: &Value) -> bool {
    cell.as_str().is_some_and(|text| text.trim_matches([',', ' ', '\n']).is_empty())
}

/// A table's cells with the empty ones between its rows left out, when rows were run together with gaps of any length
/// between them (and perhaps one at the end): only when there is a gap and every stretch between the gaps is exactly a row
/// wide, so a real empty cell inside a row is never taken for one.
pub fn cells_between_gaps<T: Clone>(cells: &[T], width: usize, is_gap: impl Fn(&T) -> bool) -> Option<Vec<T>> {
    if width == 0 || !cells.iter().any(&is_gap) {
        return None;
    }
    let stretches: Vec<&[T]> = cells.split(|cell| is_gap(cell)).filter(|stretch| !stretch.is_empty()).collect();
    (!stretches.is_empty() && stretches.iter().all(|stretch| stretch.len() == width)).then(|| stretches.concat())
}

/// Rows closed with empty cells past the table's width, each cut back to it: only when every row then is exactly the
/// table's width, so a row short of a cell is never padded or merged.
pub fn rows_cut_to_width<T: Clone>(rows: &[Vec<T>], width: usize, is_gap: impl Fn(&T) -> bool) -> Option<Vec<Vec<T>>> {
    let cut: Vec<Vec<T>> = rows
        .iter()
        .map(|row| {
            let mut row = row.clone();
            while row.len() > width && row.last().is_some_and(&is_gap) {
                row.pop();
            }
            row
        })
        .collect();
    (width >= 2 && !cut.is_empty() && cut.iter().all(|row| row.len() == width)).then_some(cut)
}

/// One row as it was written, a list or an object: its cells in order, each with the name it was given. An object read as
/// a map keeps one of two cells with the same name, and Qwen 4B named every cell of a row "front" or "back".
struct Row(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Row {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Cells;
        impl<'de> Visitor<'de> for Cells {
            type Value = Row;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a row")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut row: A) -> Result<Row, A::Error> {
                let mut cells = Vec::new();
                while let Some(cell) = row.next_element()? {
                    cells.push((String::new(), cell));
                }
                Ok(Row(cells))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut row: A) -> Result<Row, A::Error> {
                let mut cells = Vec::new();
                while let Some(cell) = row.next_entry()? {
                    cells.push(cell);
                }
                Ok(Row(cells))
            }
        }
        deserializer.deserialize_any(Cells)
    }
}

/// A table's columns and rows as they were written.
struct Written {
    columns: Vec<String>,
    rows: Vec<Row>,
}

impl<'de> Deserialize<'de> for Written {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;
        impl<'de> Visitor<'de> for Fields {
            type Value = Written;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a table")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Written, A::Error> {
                let mut table = Written { columns: Vec::new(), rows: Vec::new() };
                while let Some(name) = fields.next_key::<String>()? {
                    match name.as_str() {
                        "columns" => table.columns = fields.next_value()?,
                        "rows" => table.rows.extend(fields.next_value::<Vec<Row>>()?),
                        _ => {
                            fields.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(table)
            }
        }
        deserializer.deserialize_map(Fields)
    }
}

/// The rows of a table whose cells were written with names: under their own columns when the names are the columns',
/// else in the order written. Only when every row fills whole rows of the table.
fn named_cells(body: &str) -> Option<Vec<Value>> {
    // What the engine wrote after the card is not read.
    let table = Written::deserialize(&mut serde_json::Deserializer::from_str(body)).ok()?;
    let width = table.columns.len();
    if width == 0 {
        return None;
    }
    let mut rows = Vec::new();
    for Row(cells) in table.rows {
        if cells.is_empty() || cells.len() % width != 0 || cells.iter().any(|(_, cell)| cell.is_array() || cell.is_object()) {
            return None;
        }
        let under = |column: &String| cells.iter().find(|(name, _)| name.trim().eq_ignore_ascii_case(column.trim())).map(|(_, cell)| cell.clone());
        let in_columns: Option<Vec<Value>> = table.columns.iter().map(under).collect();
        match in_columns.filter(|_| cells.len() == width) {
            Some(row) => rows.push(Value::from(row)),
            None => rows.extend(cells.chunks(width).map(|row| row.iter().map(|(_, cell)| cell.clone()).collect::<Value>())),
        }
    }
    (!rows.is_empty()).then_some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn put_right(body: &str) -> Option<Value> {
        rows_put_right(&serde_json::from_str(body).unwrap(), body)
    }

    #[test]
    fn a_table_holds_only_with_a_cell_for_every_column() {
        let table = |rows: Value| holds(&json!({ "type": "table", "columns": ["A", "B"], "rows": rows }));
        assert!(table(json!([["1", "2"], ["3", ""], ["4", 5]])));
        for broken in [json!([]), json!([["1"]]), json!([["1", "2"], ["3", "4", "5"]]), json!([{ "front": "1", "back": "2" }]), json!(["1", "2"]), json!([["1", ["2"]]]), json!(null)] {
            assert!(!table(broken.clone()), "{broken}");
        }
        assert!(!holds(&json!({ "type": "table", "rows": [[]] })), "no columns");
    }

    #[test]
    fn rows_of_commas_go_and_the_run_together_row_is_cut() {
        let one_row = r#"{"columns":["F","A","B"],"rows":[["p","1","2","q","3","4"],[",",","],[",",","]]}"#;
        assert_eq!(put_right(one_row).unwrap(), json!([["p", "1", "2"], ["q", "3", "4"]]));
        let whole = r#"{"columns":["A","B"],"rows":[["1","2"],[",",","]]}"#;
        assert_eq!(put_right(whole).unwrap(), json!([["1", "2"]]));
        // Rows left empty to fill in by hand stay, and a table that needs nothing is left alone.
        for fine in [r#"{"columns":["Name","Paid"],"rows":[["Bo",""],["",""],["",""]]}"#, r#"{"columns":["A","B"],"rows":[["1","2"]]}"#] {
            assert_eq!(put_right(fine), None, "{fine}");
        }
        assert_eq!(put_right(r#"{"columns":["A","B"],"rows":[[",",","]]}"#), None, "nothing but commas: written again");
    }

    #[test]
    fn cells_with_names_become_rows_when_they_fill_them() {
        // One object with the same two names over and over: a map keeps the last two only.
        let same_names = r#"{"columns":["F","A","B"],"rows":[{"front":"p","back":"1","front":"2","back":"q","front":"3","back":"4"}]}"#;
        assert_eq!(put_right(same_names).unwrap(), json!([["p", "1", "2"], ["q", "3", "4"]]));
        let by_column = r#"{"columns":["City","Rain"],"rows":[{"rain":"much","city":"Vigo"},{"City":"Murcia","Rain":"little"}]}"#;
        assert_eq!(put_right(by_column).unwrap(), json!([["Vigo", "much"], ["Murcia", "little"]]));
        // Two cells a row for three columns: nothing says which one is missing.
        assert_eq!(put_right(r#"{"columns":["F","A","B"],"rows":[{"front":"p","back":"1"},{"front":"q","back":"2"},{"front":"r","back":"3"}]}"#), None);
    }
}
