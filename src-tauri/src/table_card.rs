//! What makes a table card a table: every row a list with one cell for each column. A card with "rows" that were
//! anything else was shown as headings over nothing, or as one row and commas, and called finished.

use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

/// Whether the table can be shown as it is.
pub fn holds(card: &Value) -> bool {
    let width = card["columns"].as_array().map_or(0, Vec::len);
    let whole = |row: &Value| row.as_array().is_some_and(|cells| cells.len() == width && cells.iter().all(|cell| !cell.is_array() && !cell.is_object()));
    width > 0 && card["rows"].as_array().is_some_and(|rows| !rows.is_empty() && rows.iter().all(whole) && !rows.iter().all(only_commas))
}

/// A row an engine that lost its way wrote: commas and no word. A row of empty cells, to be filled in, is none.
pub fn only_commas(row: &Value) -> bool {
    row.as_array().is_some_and(|cells| cells.iter().all(is_blank) && cells.iter().any(|cell| cell.as_str().is_some_and(|text| text.contains(','))))
}

/// A table card put right, when code can: rows run together, rows closed with empty cells, rows of commas
/// (Qwen 4B wrote its eighteen cells in one row and then four rows of ","), rows written with a name for every cell, and
/// rows that begin with a name no heading was written for.
/// None for a table that needs nothing or whose cells do not fill whole rows. `body` is the card as the engine wrote it.
pub fn put_right(card: &Value, body: &str) -> Option<Value> {
    let mut right = card.clone();
    let rows = match unnamed_first_column(card) {
        Some(rows) => {
            right["columns"].as_array_mut()?.insert(0, Value::from(""));
            rows
        }
        None => rows_put_right(card, body)?,
    };
    right["rows"] = rows;
    Some(right)
}

/// The rows of a comparison whose headings are only the things compared: every row then has one cell more, its name first.
fn unnamed_first_column(card: &Value) -> Option<Value> {
    a_cell_more(card).then(|| card["rows"].clone())
}

/// Whether every row has one cell more than there are headings, and not an empty one that only closes it.
fn a_cell_more(card: &Value) -> bool {
    let width = card["columns"].as_array().map_or(0, Vec::len);
    let rows: Option<Vec<Vec<Value>>> = card["rows"].as_array().and_then(|rows| rows.iter().map(|row| row.as_array().cloned()).collect());
    rows.is_some_and(|rows| width > 0 && !rows.is_empty() && rows.iter().all(|row| row.len() == width + 1) && rows_cut_to_width(&rows, width, is_blank).is_none())
}

fn rows_put_right(card: &Value, body: &str) -> Option<Value> {
    let width = card["columns"].as_array()?.len();
    let rows = card["rows"].as_array()?;
    if width < 2 || rows.is_empty() {
        return None;
    }
    if rows.iter().any(Value::is_object) {
        return named_cells(body).map(Value::from);
    }
    let misshapen = |rows: &[&Value]| rows.iter().any(|row| row.as_array().is_none_or(|cells| cells.len() != width));
    let kept: Vec<&Value> = rows.iter().filter(|row| !only_commas(row)).collect();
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

/// The table after a change the engine wrote, read by what is in it: engines put the whole new table where one row was
/// asked for, leave its type out, or name the cells of a row, and half of the changes were thrown away for it. None when
/// nothing changes or something of the table could get lost.
pub fn changed(current: &Value, update: &Value) -> Option<Value> {
    let op = update["op"].as_str().unwrap_or("rewrite");
    let columns = current["columns"].as_array()?;
    let mut rows = current["rows"].as_array()?.clone();
    let mut card = current.clone();
    if let Some(table) = table_in(update, 0) {
        let as_now = |table: &Value| table["columns"].as_array().is_some_and(|new| columns.len() == new.len() && columns.iter().zip(new).all(|(a, b)| same(a, b)));
        let mut table = table.clone();
        // The headings it has and a cell more: a column was added and its heading left out.
        if as_now(&table) && a_cell_more(&table) {
            table["columns"].as_array_mut()?.push(Value::from(""));
        }
        let table = put_right(&table, &table.to_string()).unwrap_or(table);
        let same_columns = as_now(&table);
        let (new_columns, new_rows) = (table["columns"].as_array()?, table["rows"].as_array()?);
        let unknown: Vec<Value> = new_rows.iter().filter(|row| !rows.iter().any(|old| same(&old[0], &row[0]))).cloned().collect();
        match op {
            "add" if same_columns && (unknown.len() == new_rows.len() || new_rows.len() < rows.len()) => rows.extend(unknown),
            "add" if new_columns.len() < columns.len() || new_rows.len() < rows.len() => return None,
            "replace" if same_columns && new_rows.len() == 1 && rows.len() > 1 => {
                let at = row_meant(&rows, update, &new_rows[0])?;
                rows[at] = new_rows[0].clone();
            }
            "replace" if new_rows.len() < rows.len() && !same_columns => return None,
            // Some of its rows. As they were, the others are not wanted; changed, each takes the place of its own.
            "replace" if new_rows.len() < rows.len() && !new_rows.iter().all(|row| rows.contains(row)) => {
                for new in new_rows {
                    let at = row_begins_as(&rows, new)?;
                    rows[at] = new.clone();
                }
            }
            _ => {
                rows = new_rows.clone();
                card["columns"] = table["columns"].clone();
                if let Some(title) = table["title"].as_str().filter(|title| !title.trim().is_empty()) {
                    card["title"] = Value::from(title);
                }
            }
        }
    } else {
        match op {
            "replace" => {
                let first = under_headings(update.get("item")?, columns, None)?;
                let at = row_meant(&rows, update, &first)?;
                rows[at] = under_headings(&update["item"], columns, Some(&rows[at]))?;
            }
            "add" => {
                let items = update.get("items").or_else(|| update.get("item"))?;
                let one_row = items.is_object() || items.as_array()?.iter().all(|cell| !cell.is_array() && !cell.is_object());
                let items = if one_row { std::slice::from_ref(items) } else { items.as_array()?.as_slice() };
                for item in items {
                    let row = under_headings(item, columns, None)?;
                    // "Add lemonade to Bo's row": some cells of a row that is there.
                    let there = item.as_object().filter(|cells| cells.len() < columns.len()).and_then(|_| rows.iter().position(|old| same(&old[0], &row[0])));
                    match there {
                        Some(at) => rows[at] = under_headings(item, columns, Some(&rows[at]))?,
                        None if !rows.contains(&row) => rows.push(row),
                        None => {}
                    }
                }
            }
            _ => return None,
        }
    }
    card["rows"] = Value::from(rows);
    (holds(&card) && card != *current).then_some(card)
}

/// A whole table anywhere in a change.
fn table_in(value: &Value, depth: usize) -> Option<&Value> {
    if value["columns"].is_array() && value["rows"].is_array() {
        return Some(value);
    }
    if depth == 3 {
        return None;
    }
    match value {
        Value::Object(fields) => fields.values().find_map(|inner| table_in(inner, depth + 1)),
        Value::Array(items) => items.iter().find_map(|inner| table_in(inner, depth + 1)),
        _ => None,
    }
}

/// The row a change is for: the one that begins as the new one does, else the one it counts to.
fn row_meant(rows: &[Value], update: &Value, new: &Value) -> Option<usize> {
    row_begins_as(rows, new).or_else(|| (update["index"].as_u64()? as usize).checked_sub(1).filter(|&at| at < rows.len()))
}

/// The only row whose first cell is the new one's.
fn row_begins_as(rows: &[Value], new: &Value) -> Option<usize> {
    let mut alike = rows.iter().enumerate().filter(|(_, row)| same(&row[0], &new[0])).map(|(at, _)| at);
    alike.next().filter(|_| alike.next().is_none())
}

/// A row as a list, from a list or from cells named as the headings are. What it leaves out stays as in `old`.
fn under_headings(item: &Value, columns: &[Value], old: Option<&Value>) -> Option<Value> {
    if item.is_array() {
        return Some(item.clone());
    }
    let cells = item.as_object().filter(|cells| !cells.is_empty())?;
    let all_known = cells.keys().all(|name| columns.iter().any(|column| same(column, &Value::from(name.as_str()))));
    let cell = |(at, column): (usize, &Value)| {
        let named = cells.iter().find(|(name, _)| same(column, &Value::from(name.as_str()))).map(|(_, cell)| cell.clone());
        named.or_else(|| old.map(|row| row[at].clone())).unwrap_or_else(|| Value::from(""))
    };
    all_known.then(|| columns.iter().enumerate().map(cell).collect())
}

/// Whether a table written again is still the first one: as many headings, and most of its rows by the names they begin with.
pub fn goes_on_from(old: &Value, new: &Value) -> bool {
    let list = |table: &Value, field: &str| table[field].as_array().cloned().unwrap_or_default();
    let (rows, new_rows) = (list(old, "rows"), list(new, "rows"));
    let kept = rows.iter().filter(|row| new_rows.iter().any(|new| same(&row[0], &new[0]))).count();
    list(old, "columns").len() == list(new, "columns").len() && kept * 2 > rows.len()
}

/// Two cells that say the same, whatever their capitals, accents and marks.
fn same(a: &Value, b: &Value) -> bool {
    let text = |cell: &Value| cell.as_str().map_or_else(|| cell.to_string(), str::to_string);
    let (a, b) = (text(a), text(b));
    a == b || (crate::routing::normalize(&a) == crate::routing::normalize(&b) && a.chars().any(char::is_alphanumeric))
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
        super::put_right(&serde_json::from_str(body).unwrap(), body).map(|card| card["rows"].clone())
    }

    #[test]
    fn a_table_written_again_is_still_the_first_one() {
        let table = |rows: Value| json!({"columns": ["Tool", "Use"], "rows": rows});
        let old = table(json!([["Saw", "cuts"], ["File", "smooths"], ["Drill", "bores"]]));
        assert!(goes_on_from(&old, &table(json!([["saw", "cuts wood"], ["Drill", "bores"], ["Plane", "levels"], ["Vice", "holds"]]))));
        assert!(!goes_on_from(&old, &table(json!([["cuts", "Saw"], ["smooths", "File"], ["Drill", "bores"], ["x", "y"]]))));
        assert!(!goes_on_from(&old, &json!({"columns": ["Tool"], "rows": [["Saw"], ["File"], ["Drill"]]})));
    }

    #[test]
    fn a_comparison_keeps_the_names_of_its_rows() {
        let body = r#"{"columns":["Bus","Tram"],"rows":[["Price","2","3"],["Speed","slow","quick"]]}"#;
        let right = super::put_right(&serde_json::from_str(body).unwrap(), body).unwrap();
        assert_eq!(right["columns"], json!(["", "Bus", "Tram"]));
        assert_eq!(right["rows"], json!([["Price", "2", "3"], ["Speed", "slow", "quick"]]));
        // Closed with an empty cell, not named.
        assert_eq!(put_right(r#"{"columns":["A","B"],"rows":[["1","2",""],["3","4",""]]}"#).unwrap(), json!([["1", "2"], ["3", "4"]]));
    }

    #[test]
    fn a_change_is_read_by_what_it_holds() {
        let now = json!({ "type": "table", "title": "Jobs", "columns": ["Who", "Job", "Day"], "rows": [["Kim", "cook", "Monday"], ["Bo", "wash", "Friday"], ["Mia", "shop", "Sunday"]] });
        let rows = |update: Value| changed(&now, &update).map(|card| card["rows"].clone());
        let whole = json!({ "columns": ["Who", "Job", "Day"], "rows": [["Kim", "cook", "Monday"], ["Bo", "iron", "Friday"], ["Mia", "shop", "Sunday"]] });
        // The whole new table, wherever it stands; its type and title are the card's.
        for update in [
            json!({ "op": "replace", "index": 2, "item": whole }),
            json!({ "op": "add", "items": [whole] }),
            json!({ "op": "rewrite", "artifact": whole }),
            whole.clone(),
        ] {
            let card = changed(&now, &update).unwrap_or_else(|| panic!("{update}"));
            assert_eq!((&card["rows"], &card["type"], &card["title"]), (&whole["rows"], &json!("table"), &json!("Jobs")));
        }
        let fewer = json!([["Mia", "shop", "Sunday"], ["Bo", "wash", "Friday"]]);
        assert_eq!(rows(json!({ "op": "replace", "index": 1, "item": { "columns": now["columns"], "rows": fewer } })).unwrap(), fewer);
        // Two of three, changed: the third stays.
        let two = json!([["Mia", "rest", "Sunday"], ["Bo", "iron", "Friday"]]);
        assert_eq!(
            rows(json!({ "op": "replace", "index": 2, "item": { "columns": now["columns"], "rows": two } })).unwrap(),
            json!([["Kim", "cook", "Monday"], ["Bo", "iron", "Friday"], ["Mia", "rest", "Sunday"]])
        );
        // A column more without its heading: the headings it had stay over their own cells.
        let more = json!([["Kim", "cook", "Monday", "3"], ["Bo", "wash", "Friday", "1"], ["Mia", "shop", "Sunday", "2"]]);
        let card = changed(&now, &json!({ "op": "rewrite", "artifact": { "columns": now["columns"], "rows": more } })).unwrap();
        assert_eq!((&card["columns"], &card["rows"]), (&json!(["Who", "Job", "Day", ""]), &more));
        // One row, as a list, under the headings or as a small table: put in its place, whatever number it was given.
        let bo = json!([["Kim", "cook", "Monday"], ["Bo", "iron", "Friday"], ["Mia", "shop", "Sunday"]]);
        for item in [json!(["Bo", "iron", "Friday"]), json!({ "who": "Bo", "job": "iron" }), json!({ "columns": now["columns"], "rows": [["Bo", "iron", "Friday"]] })] {
            assert_eq!(rows(json!({ "op": "replace", "index": 3, "item": item })).unwrap(), bo, "{item}");
        }
        assert_eq!(rows(json!({ "op": "replace", "index": 2, "item": ["Lee", "wash", "Friday"] })).unwrap()[1], json!(["Lee", "wash", "Friday"]));
        assert_eq!(rows(json!({ "op": "add", "items": [{ "Who": "Bo", "Job": "iron" }] })).unwrap(), bo);
        for items in [json!([["Lee", "iron", "Tuesday"]]), json!(["Lee", "iron", "Tuesday"]), json!([{ "Day": "Tuesday", "Who": "Lee", "Job": "iron" }]), json!([{ "columns": now["columns"], "rows": [["Lee", "iron", "Tuesday"]] }])] {
            let added = rows(json!({ "op": "add", "items": items })).unwrap_or_else(|| panic!("{items}"));
            assert_eq!((added.as_array().unwrap().len(), &added[3]), (4, &json!(["Lee", "iron", "Tuesday"])));
        }
        // Nothing new, nothing readable, or a piece that would take the table's place: it stays.
        for update in [
            json!({ "op": "rewrite", "artifact": now }),
            json!({ "op": "add", "items": [["Kim", "cook", "Monday"]] }),
            json!({ "op": "add", "items": [{ "columns": ["Hours"], "rows": [["1"], ["2"], ["3"]] }] }),
            json!({ "op": "replace", "index": 1, "item": { "columns": ["Who", "Hours"], "rows": [["Kim", "1"]] } }),
            json!({ "op": "replace", "index": 2, "item": { "name": "Bo", "row": ["iron", "Friday"] } }),
            json!({ "op": "replace", "index": 1, "item": { "columns": now["columns"], "rows": [["Lee", "iron", "Tuesday"], ["Bo", "iron", "Friday"]] } }),
            json!({ "op": "replace", "index": 9, "item": ["Lee", "iron", "Tuesday"] }),
            json!({ "op": "add", "items": [["Lee", "iron"]] }),
        ] {
            assert_eq!(changed(&now, &update), None, "{update}");
        }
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
