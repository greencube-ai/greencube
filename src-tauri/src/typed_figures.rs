//! The figures a person typed for a table ("Senda Rioja 12, Mareta Rueda 9"), and whether the table holds them. A small
//! engine wrote "Variable" into the price column of things whose prices stood in the message.

use serde_json::Value;
use std::collections::BTreeSet;

/// How many of the figures typed from the first of the table's rows on stand nowhere in it. None when the message does not
/// give the table's rows: fewer than two of them are named in it, or it has more figures than the table has cells (a text
/// to be summed up).
pub fn missing(message: &str, table: &Value) -> Option<usize> {
    let rows = table["rows"].as_array()?;
    let said = words(message);
    let named: Vec<usize> = rows.iter().filter_map(|row| place_of(&words(&text(row.get(0)?)), &said)).collect();
    if named.len() < 2 {
        return None;
    }
    let typed = figures(&message[*named.iter().min()?..]);
    if typed.len() > rows.len() * table["columns"].as_array()?.len() {
        return None;
    }
    let cells = table["columns"].as_array()?.iter().chain(rows.iter().filter_map(Value::as_array).flatten());
    let held: BTreeSet<String> = cells.flat_map(|cell| { let cell = text(cell); let mut held = figures(&cell); held.extend(figures(&closed_up(&cell))); held }).collect();
    Some(typed.difference(&held).count())
}

/// Whether so many are missing that the table is worth writing again: one may have been worked into another or left out
/// on purpose.
pub fn too_many(missing: usize, table: &Value) -> bool {
    missing >= 2 && missing * 2 >= table["rows"].as_array().map_or(0, Vec::len)
}

/// Whether the message gives a list of prices ("rope 8.20 EUR, tent 95 EUR, stove 31 EUR"): three things, each with its own.
pub fn gives_prices(message: &str) -> bool {
    let things = message.split(['\n', ';']).flat_map(|line| line.split(", "));
    let priced = |thing: &&str| {
        let figures = thing.split_whitespace().filter(|word| word.contains(|c: char| c.is_ascii_digit())).collect::<Vec<_>>();
        thing.split(|c: char| !c.is_alphabetic()).any(|word| word.chars().count() >= 3 && !crate::currency::names_money(word))
            && !figures.is_empty()
            && (crate::currency::names_money(thing) || figures.iter().any(|figure| to_the_cent(figure)))
    };
    things.filter(priced).nth(2).is_some()
}

/// "68.40" and "68,40".
fn to_the_cent(figure: &str) -> bool {
    let figure = figure.trim_matches(|c: char| !c.is_ascii_digit());
    figure.rsplit_once(['.', ',']).is_some_and(|(whole, cents)| {
        cents.len() == 2 && [whole, cents].iter().all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    })
}

fn text(cell: &Value) -> String {
    cell.as_str().map_or_else(|| cell.to_string(), str::to_string)
}

/// The words of a text, plain, each with where it begins.
fn words(text: &str) -> Vec<(usize, String)> {
    let mut words = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                words.push((from, crate::routing::normalize(&text[from..at]).trim().to_string()));
                start = None;
            }
            _ => {}
        }
    }
    words
}

/// Where a row's name stands in the message: its first two words side by side, or its only one.
fn place_of(name: &[(usize, String)], said: &[(usize, String)]) -> Option<usize> {
    let begins = &name[..name.len().min(2)];
    if !begins.iter().any(|(_, word)| word.chars().any(char::is_alphabetic)) {
        return None;
    }
    said.windows(begins.len()).find(|here| here.iter().zip(begins).all(|(a, b)| a.1 == b.1)).map(|here| here[0].0)
}

/// The figures of a text, each written one way: "4,80", "4.80" and "4.8" are the same, and so are "1.000" and "1000".
fn figures(text: &str) -> BTreeSet<String> {
    let mark = |c: char| c == '.' || c == ',';
    text.split(|c: char| !c.is_ascii_digit() && !mark(c))
        .map(|figure| figure.trim_matches(mark))
        .filter(|figure| !figure.is_empty())
        .map(|figure| {
            let digits = |part: &str| part.replace(mark, "");
            match figure.rfind(mark) {
                // Three digits after the mark are thousands.
                Some(at) if figure.len() - at != 4 => {
                    let after = figure[at + 1..].trim_end_matches('0');
                    if after.is_empty() { digits(&figure[..at]) } else { format!("{}.{after}", digits(&figure[..at])) }
                }
                _ => digits(figure),
            }
        })
        .collect()
}

/// A cell with the spaces inside its figures taken out ("1 000").
fn closed_up(cell: &str) -> String {
    let chars: Vec<char> = cell.chars().collect();
    let digit = |at: Option<usize>| at.and_then(|at| chars.get(at)).is_some_and(char::is_ascii_digit);
    chars.iter().enumerate().filter(|(at, c)| !(c.is_whitespace() && digit(at.checked_sub(1)) && digit(Some(at + 1)))).map(|(_, c)| c).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lost(message: &str, columns: Value, rows: Value) -> Option<usize> {
        let table = json!({ "type": "table", "columns": columns, "rows": rows });
        missing(message, &table).filter(|missing| too_many(*missing, &table))
    }

    #[test]
    fn typed_figures_left_out_are_counted() {
        let ask = "a table of 3 lamps with room and watts: Arc lamp hall 40, Globe attic 25, Reed lamp porch 15";
        let columns = json!(["Lamp", "Room", "Watts"]);
        assert_eq!(lost(ask, columns.clone(), json!([["Arc lamp", "Hall", "varies"], ["Globe", "Attic", "varies"], ["Reed lamp", "Porch", "varies"]])), Some(3));
        // One of them taken into the name.
        assert_eq!(lost(ask, columns.clone(), json!([["Arc lamp hall 40", "Hall", "?"], ["Globe", "Attic", "?"], ["Reed lamp", "Porch", "?"]])), Some(2));
        assert_eq!(lost(ask, columns, json!([["Arc lamp", "Hall", "40 W"], ["Globe", "Attic", 25], ["Reed lamp", "Porch", "15"]])), None);
    }

    #[test]
    fn a_list_of_prices_is_told_from_a_question_about_them() {
        assert!(gives_prices("table of my gear: rope 8.20 EUR, tent 95 EUR, stove 31 EUR"));
        assert!(gives_prices("corda 8,20\nllanterna 12,50\nfogonet 31,00"));
        assert!(gives_prices("cuerda 8 €, tienda 95 € y mochila, hornillo 31 €"));
        assert!(!gives_prices("what do a rope, a tent and a stove cost in euros"));
        assert!(!gives_prices("price in euros of the model 16, the model 17, the model 18"));
        assert!(!gives_prices("a flight for less than 90 euros"));
    }

    #[test]
    fn a_figure_is_the_same_however_it_is_written() {
        let ask = "Tabelle: Säge 1000 g 4.80, Hobel 2.500 g 12,5, Zange 300 g 7";
        assert_eq!(lost(ask, json!(["Was", "Gewicht", "Preis"]), json!([["Säge", "1.000 g", "4,80 €"], ["Hobel", "2 500 g", "12,50 €"], ["Zange", "300 g", "7,00 €"]])), None);
    }

    #[test]
    fn a_message_that_does_not_give_the_rows_asks_for_nothing() {
        // What is asked about, not what goes in.
        assert_eq!(lost("a table of 4 lakes over 1000 km2 in 2024, 3 columns", json!(["Lake", "Area"]), json!([["Ladoga", "17,700"], ["Onega", "9,700"]])), None);
        // Figures before the first name are how many, not data.
        assert_eq!(lost("the 2 best of 10 for 2 people: Oslo or Turin", json!(["City", "Why"]), json!([["Oslo", "sea"], ["Turin", "food"]])), None);
        // A long text with more figures than the table has room for.
        let long = "Oslo 1 2 3 4 5 6 7 8 9, Turin 10 11 12";
        assert_eq!(lost(long, json!(["City", "Why"]), json!([["Oslo", "sea"], ["Turin", "food"]])), None);
        assert_eq!(lost("", json!(["A"]), json!([])), None);
    }
}
