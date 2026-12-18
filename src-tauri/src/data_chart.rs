//! Charts of data, drawn by code from the numbers themselves: the person's
//! ("a bar chart of my marks: maths 7, english 8, science 6") or a table in the
//! answer. The engine never writes a number of the chart, so every bar is the
//! height it says (see `graph` for curves from formulas).

use serde_json::{json, Value};

/// A chart of data asked for: a chart word and the data in the message, or a
/// kind of chart that is only ever of data ("bar chart", "histogram").
pub fn chart_asked(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let spaced = format!(" {} ", plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    const DATA_CHARTS: &[&str] = &[
        " bar chart ", " bar graph ", " bar charts ", " column chart ", " histogram ", " pie chart ", " grafico de barras ", " grafica de barras ", " diagrama de barras ", " histograma ",
        " grafico circular ", " grafica circular ", " diagrama de sectores ", " grafico de sectores ", " diagramme en barres ", " diagramme circulaire ", " balkendiagramm ", " saulendiagramm ",
        " kreisdiagramm ", " grafico de barras ", " grafico a barre ", " istogramma ",
    ];
    DATA_CHARTS.iter().any(|p| spaced.contains(p))
        || (crate::visual_intent::asked(message) == crate::visual_intent::Visual::Diagram && pairs_in(message).len() >= 3)
        || (wants_to_see_it(&spaced) && pairs_in(message).len() >= 3)
}

/// Their numbers, and a wish to see them rather than a chart word: "got these
/// grades: maths 6, english 8 … i wanna see them side by side", "temps this
/// week … want to see the trend" were answered in text (robot, 2026-11-07).
fn wants_to_see_it(spaced: &str) -> bool {
    const SEE: &[&str] = &[
        " see them ", " see it ", " see the trend ", " see how ", " side by side ", " visualize ", " visualise ",
        " compare them ", " show them ", " show it ", " trend ", " verlos ", " verlas ", " verlo ", " ver la evolucion ",
        " ver como ", " ver la tendencia ", " comparar ", " compararlos ", " tendencia ", " evolucion ", " visualizar ",
        " mostrar ", " muestramelos ", " ensenamelos ",
    ];
    SEE.iter().any(|w| spaced.contains(w))
}

/// "maths 7, english 8.5, science: 6" or one per line: each name with its number.
pub fn pairs_in(text: &str) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    // After a colon that opens the list, if there is one: "my marks: maths 7, …".
    let body = match text.split_once(':') {
        Some((head, rest)) if head.split_whitespace().count() >= 2 && rest.matches(|c: char| c.is_ascii_digit()).count() >= 3 => rest,
        _ => text,
    };
    // "maths 7,5, english 8" and "rent 1,200, food 300": a comma between digits is
    // part of the number, so the list is not split there (review, 2026-11-07).
    let body = &numbers_kept_whole(body);
    for part in body.split([',', ';', '\n']).flat_map(|p| p.split(" and ")).flat_map(|p| p.split(" y ")) {
        let part = part.trim().trim_end_matches(['.', '!', '?']);
        // The number is the last thing: "maths 7", "Mon: 12.5", "science = 6", "Jan 200€".
        let cleaned: String = part.chars().map(|c| if c == '€' || c == '$' || c == '%' || c == '£' { ' ' } else { c }).collect();
        let tokens: Vec<&str> = cleaned.split_whitespace().collect();
        let Some((last, name)) = tokens.split_last() else { continue };
        let Ok(value) = last.replace(',', ".").parse::<f64>() else { continue };
        let name = name.join(" ").trim_end_matches([':', '=', '-', '–']).trim().to_string();
        if name.is_empty() || name.chars().count() > 30 || name.split_whitespace().count() > 4 || !name.chars().any(char::is_alphanumeric) || !value.is_finite() {
            continue;
        }
        out.push((name, value));
    }
    if out.len() < 3 {
        // The number first: "18 walk, 12 bus" or "18 walk 12 bus 7 car 3 bike".
        out = numbers_first(body);
    }
    if out.len() < 3 || out.len() > 16 {
        return Vec::new();
    }
    out
}

/// A comma between digits as a number writes it: "1,200" (three digits after) is
/// thousands and goes, "7,5" is a decimal comma and becomes "7.5".
fn numbers_kept_whole(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, c) in chars.iter().enumerate() {
        if *c == ',' && i > 0 && chars[i - 1].is_ascii_digit() && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()) {
            let after = chars[i + 1..].iter().take_while(|d| d.is_ascii_digit()).count();
            if after == 3 {
                continue;
            }
            out.push('.');
            continue;
        }
        out.push(*c);
    }
    out
}

/// "18 walk 12 bus 7 car 3 bike": each number with the words after it, up to
/// the next number.
fn numbers_first(text: &str) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    let mut current: Option<(f64, Vec<String>)> = None;
    for token in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|t| !t.is_empty()) {
        let bare = token.trim_end_matches(['.', '%', '€', '$']).trim_start_matches(['$', '€']);
        match bare.replace(',', ".").parse::<f64>() {
            Ok(value) if value.is_finite() => {
                if let Some((v, words)) = current.take() {
                    // A category is a word or three; a number followed by a whole phrase
                    // ("asked 40 ppl how they get to school") is context, not data.
                    if !words.is_empty() && words.len() <= 3 {
                        out.push((words.join(" "), v));
                    }
                }
                current = Some((value, Vec::new()));
            }
            _ => {
                if let Some((_, words)) = current.as_mut() {
                    if token.chars().any(char::is_alphabetic) {
                        words.push(token.trim_matches(|c: char| !c.is_alphanumeric()).to_string());
                    }
                }
            }
        }
    }
    if let Some((v, words)) = current {
        if !words.is_empty() && words.len() <= 3 {
            out.push((words.join(" "), v));
        }
    }
    out
}

/// A markdown table in the answer with a name column and a number column:
/// the first column of names and the first column after it that is all numbers.
pub fn pairs_in_table(answer: &str) -> Vec<(String, f64)> {
    table_data(answer).map(|(_, pairs)| pairs).unwrap_or_default()
}

/// A number as tables write it: "3,300,000", "3.300.000", "Approximately
/// 680,000", "1.6 million", "1,6 millones", "34%". None when the cell is words.
pub fn cell_number(cell: &str) -> Option<f64> {
    cell_number_with(cell, false)
}

/// The same, with "800.000" read as thousands (`dot_thousands`): decided per
/// column by `table_data`, as "800.000" is 800 thousand beside "3,300,000" and
/// 800 beside "9.807".
fn cell_number_with(cell: &str, dot_thousands: bool) -> Option<f64> {
    let lower = crate::text_safe::lower(&cell.trim());
    let words = lower.split_whitespace().count();
    if words == 0 || words > 6 {
        return None;
    }
    let start = lower.find(|c: char| c.is_ascii_digit())?;
    // Only qualifiers before the number: "approximately", "about", "~".
    let before = lower[..start].trim().trim_end_matches(['~', '≈', '$', '€', '£', '-', ' ']);
    const QUALIFIERS: &[&str] = &["", "approximately", "approx", "approx.", "about", "around", "roughly", "aprox", "aprox.", "aproximadamente", "unos", "unas", "cerca de", "alrededor de", "environ", "etwa", "circa", "ca."];
    if !QUALIFIERS.contains(&before) {
        return None;
    }
    let digits: String = lower[start..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | ' ' | '\u{a0}')).collect();
    let digits = digits.trim().replace(['\u{a0}', ' '], "");
    let commas = digits.matches(',').count();
    let dots = digits.matches('.').count();
    let thousands = |sep: char| digits.split(sep).skip(1).all(|g| g.len() == 3) && digits.split(sep).next().is_some_and(|g| (1..=3).contains(&g.len()));
    let normal = if commas > 0 && dots > 0 {
        // The last one is the decimal mark.
        if digits.rfind(',') > digits.rfind('.') { digits.replace('.', "").replace(',', ".") } else { digits.replace(',', "") }
    } else if commas > 0 {
        if commas > 1 || thousands(',') { digits.replace(',', "") } else { digits.replace(',', ".") }
    } else if (dots > 1 || dot_thousands) && thousands('.') {
        digits.replace('.', "")
    } else {
        digits
    };
    let mut value: f64 = normal.parse().ok()?;
    // Whole words only: "millas" and "millilitres" are no millions (review, 2026-11-07).
    let after: Vec<&str> = lower[start..].split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |w: &str| after.contains(&w);
    if has("billón") || has("billones") || has("billon") {
        value *= 1e12;
    } else if has("billion") || has("billions") || (has("mil") && (has("millones") || has("millón"))) || has("bn") {
        value *= 1e9;
    } else if has("million") || has("millions") || has("millón") || has("millones") || has("millon") || has("mio") || has("mill") {
        value *= 1e6;
    } else if has("thousand") || has("thousands") || has("mil") || has("k") {
        value *= 1e3;
    }
    value.is_finite().then_some(value)
}

/// The rows of the last table in an answer: a markdown table or a table card.
fn table_rows(answer: &str) -> Option<(String, Vec<String>, Vec<Vec<String>>)> {
    // A table card: {"type":"table","title":…,"columns":[…],"rows":[[…]]}.
    for block in answer.split("<greencube_artifact>").skip(1).collect::<Vec<_>>().into_iter().rev() {
        let json = block.split("</greencube_artifact>").next().unwrap_or("");
        if let Ok(card) = serde_json::from_str::<Value>(json) {
            if card.get("type").and_then(Value::as_str) == Some("table") {
                let text = |v: &Value| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
                let columns: Vec<String> = card.get("columns")?.as_array()?.iter().map(text).collect();
                let rows: Vec<Vec<String>> = card.get("rows")?.as_array()?.iter().filter_map(|r| r.as_array().map(|r| r.iter().map(text).collect())).collect();
                let title = card.get("title").and_then(Value::as_str).unwrap_or("").to_string();
                return Some((title, columns, rows));
            }
        }
    }
    let rows: Vec<Vec<String>> = answer
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('|') && !l.trim_matches(['|', ' ', '-', ':']).is_empty())
        .map(|l| l.trim_matches('|').split('|').map(|c| c.trim().trim_matches('*').to_string()).collect())
        .collect();
    let (head, body) = rows.split_first()?;
    Some((String::new(), head.clone(), body.to_vec()))
}

/// A table's names and numbers: the first column of words, the first column of
/// numbers that is not a ranking (1, 2, 3…), and a title (the card's, or the
/// numbers' header). None under three rows.
pub fn table_data(answer: &str) -> Option<(String, Vec<(String, f64)>)> {
    let (title, head, body) = table_rows(answer)?;
    if body.len() < 3 {
        return None;
    }
    let width = head.len().max(body.iter().map(Vec::len).max().unwrap_or(0));
    let numeric = |c: usize| body.iter().all(|r| r.get(c).is_some_and(|cell| cell_number(cell).is_some()));
    let ranking = |c: usize| body.iter().enumerate().all(|(i, r)| r.get(c).and_then(|cell| cell_number(cell)) == Some((i + 1) as f64));
    let name_col = (0..width).find(|&c| !numeric(c))?;
    let value_col = (0..width).find(|&c| c != name_col && numeric(c) && !ranking(c))?;
    // Dots mean thousands in this column when its other numbers run to thousands.
    let dot_thousands = body.iter().filter_map(|r| r.get(value_col)).any(|cell| {
        let digits: String = cell.chars().filter(|c| c.is_ascii_digit() || matches!(c, ',' | '.')).collect();
        digits.matches('.').count() > 1 || (digits.contains(',') && !digits.contains('.') && cell_number(cell).is_some_and(|v| v >= 1000.0))
    });
    let pairs: Vec<(String, f64)> = body
        .iter()
        .filter_map(|r| Some((r.get(name_col)?.clone(), cell_number_with(r.get(value_col)?, dot_thousands)?)))
        .filter(|(n, _)| !n.is_empty() && !n.to_lowercase().starts_with("total"))
        .collect();
    if pairs.len() < 3 || pairs.len() > 16 {
        return None;
    }
    let title = if title.trim().is_empty() { head.get(value_col).cloned().unwrap_or_default() } else { title };
    Some((title, pairs))
}

/// A histogram of bare numbers ("test scores: 45 52 58 61 …"): the values
/// grouped into equal ranges, the count in each the height of its bar. Five to
/// eight ranges of round width, as a statistics book draws them.
pub fn histogram_of(message: &str) -> Vec<(String, f64)> {
    let plain = crate::routing::normalize(message);
    if !["histogram", "histograma", "histogramme", "histogramm", "istogramma", "frequency", "frecuencia", "frecuencias"].iter().any(|w| plain.contains(w)) {
        return Vec::new();
    }
    let body = message.split_once(':').map(|(_, rest)| rest).unwrap_or(message);
    let body = &numbers_kept_whole(body);
    let values: Vec<f64> = body
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter_map(|t| t.trim_end_matches(['.', '%']).replace(',', ".").parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .collect();
    if values.len() < 6 {
        return Vec::new();
    }
    let (low, high) = values.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    if high <= low {
        return Vec::new();
    }
    // A round width giving five to eight ranges: 1, 2, 5, 10, 20, 50...
    let target = (high - low) / 6.0;
    let power = 10f64.powf(target.log10().floor());
    let width = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * power).find(|w| (high - low) / w <= 8.0).unwrap_or(power * 10.0);
    let start = (low / width).floor() * width;
    let mut bins: Vec<(String, f64)> = Vec::new();
    let mut from = start;
    while from <= high && bins.len() < 12 {
        let to = from + width;
        let count = values.iter().filter(|v| **v >= from && (**v < to || (to > high && **v <= high))).count();
        let shown = |v: f64| if (v - v.round()).abs() < 1e-9 { format!("{}", v as i64) } else { format!("{v:.1}") };
        bins.push((format!("{}–{}", shown(from), shown(to)), count as f64));
        from = to;
    }
    bins
}

/// The bar chart card, from the person's numbers or the answer's table.
pub fn chart_to_show(message: &str, answer: &str) -> Option<Value> {
    // "now chart it" after a table: a chart word, and the data in the answer.
    let chart_word = crate::routing::normalize(message)
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| matches!(w, "chart" | "charts" | "graph" | "plot" | "grafica" | "grafico" | "graficalo" | "graficala" | "histogram" | "histograma" | "barras"));
    if !chart_asked(message) && !(chart_word && !pairs_in_table(answer).is_empty()) {
        return None;
    }
    let histogram = histogram_of(message);
    if !histogram.is_empty() {
        return Some(json!({
            "type": "bars",
            "title": chart_title(message),
            "bars": histogram.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect::<Vec<_>>(),
        }));
    }
    let mut pairs = pairs_in(message);
    let mut title = chart_title(message);
    if pairs.is_empty() {
        let (table_title, table_pairs) = table_data(answer)?;
        pairs = table_pairs;
        if title == "Chart" && !table_title.trim().is_empty() {
            title = table_title;
        }
    }
    if pairs.is_empty() {
        return None;
    }
    Some(json!({
        "type": "bars",
        "title": title,
        "bars": pairs.iter().map(|(label, value)| json!({ "label": label, "value": value })).collect::<Vec<_>>(),
    }))
}

/// What is charted, from the words before the data: "make a bar chart of my
/// marks: …" is "My marks", "gráfico de barras de mis gastos" "Mis gastos" (it
/// was the whole ask, robot 2026-11-06).
fn chart_title(message: &str) -> String {
    let head = message.split_once(':').map(|(head, _)| head).unwrap_or("").trim();
    // The person's own words, compared without accents or capitals.
    let original: Vec<&str> = head.split_whitespace().collect();
    let plain: Vec<String> = original.iter().map(|w| crate::routing::normalize(w)).collect();
    let words: Vec<&str> = plain.iter().map(String::as_str).collect();
    const KIND: &[&str] = &["chart", "graph", "histogram", "barras", "sectores", "circular", "grafico", "grafica", "diagrama", "barres", "balkendiagramm", "plot"];
    const JOINT: &[&str] = &["of", "de", "for", "para", "sobre", "on", "des", "du", "von", "do", "da", "di", "del"];
    // Words that only ask, never a title: "pie chart pls" was titled "Pls" (robot, 2026-11-07).
    const FILLER: &[&str] = &["pls", "plz", "please", "porfa", "porfi", "por", "favor", "now", "ahora", "me", "it", "lo", "la", "this", "esto", "eso", "that"];
    let start = words.iter().rposition(|w| KIND.contains(w)).map(|at| at + 1).unwrap_or(0);
    let skip = words[start..].iter().take_while(|w| JOINT.contains(w)).count();
    let kept: Vec<&str> = original[start + skip..].iter().zip(&words[start + skip..]).filter(|(_, w)| !FILLER.contains(w)).map(|(o, _)| *o).collect();
    let mut title = kept.join(" ");
    // Nothing left: the words before the data say what it is ("our class voted on
    // the trip, 14 museum 9 beach").
    if title.is_empty() {
        if let Some((_, rest)) = message.split_once(':') {
            let before_number: String = rest.chars().take_while(|c| !c.is_ascii_digit()).collect();
            let before_number = before_number.trim().trim_end_matches([',', ';', ':', '-', ' ']);
            if (1..=8).contains(&before_number.split_whitespace().count()) {
                title = before_number.to_string();
            }
        }
    }
    let mut chars = title.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Chart".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers given with a wish to see them, no chart word (2026-11-07).
    #[test]
    fn numbers_to_see_are_charted() {
        assert!(chart_asked("my spending this month: food 120, rent 400, games 60, bus 30. want to see them side by side"));
        assert!(chart_asked("quiero ver la evolución de mis notas: enero 5, febrero 6, marzo 8, abril 7"));
        assert!(chart_asked("steps per day: mon 4000, tue 6500, wed 8000, thu 3000. whats the trend?"));
        // A trend with no numbers, or numbers with no wish to see them.
        assert!(!chart_asked("I want to see the trend in fashion this year"));
        assert!(!chart_asked("compare mitosis and meiosis"));
        assert!(!chart_asked("my marks: maths 7, english 8, science 6. what is my average?"));
    }

    #[test]
    fn data_is_read_and_charted() {
        let pairs = pairs_in("make a bar chart of my marks: maths 7, english 8.5, science 6 and history 9");
        assert_eq!(pairs, vec![("maths".into(), 7.0), ("english".into(), 8.5), ("science".into(), 6.0), ("history".into(), 9.0)]);
        assert!(chart_asked("gráfico de barras de mis gastos"));
        assert!(chart_asked("graph these: Mon 12, Tue 15, Wed 9"));
        assert!(!chart_asked("graph y = x^2 - 4"));
        assert!(!chart_asked("draw a diagram of the heart"));
        let card = chart_to_show("bar chart of the votes: Ana 12, Luis 7, Marta 15", "").unwrap();
        assert_eq!(card["title"], json!("The votes"));
        assert_eq!(chart_title("make a bar chart of my marks: maths 7"), "My marks");
        assert_eq!(chart_title("hazme un gráfico de barras de mis gastos: comida 50"), "Mis gastos");
        assert_eq!(card["bars"].as_array().unwrap().len(), 3);
        let table = "| Planet | Moons |\n|---|---|\n| Earth | 1 |\n| Mars | 2 |\n| Jupiter | 95 |\n| Total | 98 |";
        assert_eq!(pairs_in_table(table), vec![("Earth".into(), 1.0), ("Mars".into(), 2.0), ("Jupiter".into(), 95.0)]);
        assert!(chart_to_show("make a bar chart of the moons of the planets", table).is_some());
        assert!(chart_to_show("make a bar chart of the moons of the planets", "No table here.").is_none());
        assert!(chart_to_show("now chart it", table).is_some());
        // Real tables: a ranking column, "Approximately 3,300,000", a table card.
        let ranked = "| Rank | City | Estimated Population |\n| :--- | :--- | :--- |\n| 1 | Madrid | Approximately 3,300,000 |\n| 2 | Barcelona | Approximately 1,600,000 |\n| 3 | Valencia | Approximately 800,000 |";
        let (_, cities) = table_data(ranked).unwrap();
        assert_eq!(cities, vec![("Madrid".into(), 3_300_000.0), ("Barcelona".into(), 1_600_000.0), ("Valencia".into(), 800_000.0)]);
        let card = r#"<greencube_artifact>{"columns":["City","Population"],"rows":[["Madrid","3,300,000"],["Barcelona","1.6 million"],["Valencia","800.000"],["Sevilla","1,6 millones"]],"title":"Biggest cities","type":"table"}</greencube_artifact>"#;
        let (title, cities) = table_data(card).unwrap();
        assert_eq!(title, "Biggest cities");
        assert_eq!(cities.iter().map(|(_, v)| *v).collect::<Vec<_>>(), [3_300_000.0, 1_600_000.0, 800_000.0, 1_600_000.0]);
        assert_eq!(chart_to_show("now chart it", card).unwrap()["title"], json!("Biggest cities"));
        assert_eq!(cell_number("34%"), Some(34.0));
        assert_eq!(cell_number("12 millas"), Some(12.0));
        assert_eq!(cell_number("2 billones"), Some(2e12));
        let marks = pairs_in("chart of my marks: maths 7,5, english 8, rent 1,200, art 6");
        assert_eq!(marks.iter().map(|(_, v)| *v).collect::<Vec<_>>(), [7.5, 8.0, 1200.0, 6.0], "{marks:?}");
        assert_eq!(cell_number("12.5"), Some(12.5));
        let science = "| Planet | g (m/s²) |
|---|---|
| Earth | 9.807 |
| Mars | 3.721 |
| Venus | 8.870 |";
        assert_eq!(table_data(science).unwrap().1[0].1, 9.807);
        assert_eq!(cell_number("the capital"), None);
        assert_eq!(chart_title("pie chart pls: our class voted on the trip, 14 museum 9 beach 5 zoo"), "Our class voted on the trip");
        assert!(chart_to_show("now explain it", table).is_none());
        let pie = pairs_in("pie chart: asked 40 ppl how they get to school, 18 walk 12 bus 7 car 3 bike");
        assert_eq!(pie.iter().map(|(_, v)| *v).collect::<Vec<_>>(), [18.0, 12.0, 7.0, 3.0], "{pie:?}");
        assert_eq!(pie[0].0, "walk");
        // Bare numbers make a histogram: every value counted once, in round ranges.
        let bins = histogram_of("histogram of these test scores pls: 45 52 58 61 63 67 70 72 75 78 81 88 92");
        assert_eq!(bins.iter().map(|(_, c)| *c).sum::<f64>(), 13.0);
        assert_eq!(bins.first().unwrap().0, "40–50");
        assert!(chart_to_show("histogram of these test scores pls: 45 52 58 61 63 67 70 72 75 78 81 88 92", "").is_some());
    }
}
