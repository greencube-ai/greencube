//! A "Total" row in a table the engine wrote is added up again by code. Small engines
//! write a budget whose total is not the sum of its rows; arithmetic is the app's job.

/// One amount as written: what comes before and after the digits, and how it groups.
struct Amount {
    value: f64,
    before: String,
    after: String,
    decimals: usize,
    /// The separator for thousands and the decimal mark as written.
    thousands: Option<char>,
    decimal: char,
}

/// "€1,234.50", "1.234,50 €", "$300", "45 kg" — one number in a cell, or None.
fn amount(cell: &str) -> Option<Amount> {
    let cell = cell.trim().trim_matches('*').trim();
    let first = cell.find(|c: char| c.is_ascii_digit())?;
    let last = cell.rfind(|c: char| c.is_ascii_digit())?;
    let (before, digits, after) = (&cell[..first], &cell[first..=last], &cell[last + 1..]);
    // Only a symbol or a unit around it: "3 x 15" or "2-4" is not one amount.
    if before.chars().any(|c| c.is_alphanumeric()) && before.trim().chars().count() > 3 {
        return None;
    }
    if !digits.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '.') || before.contains('-') {
        return None;
    }
    let commas = digits.matches(',').count();
    let dots = digits.matches('.').count();
    // Which mark is the decimal one: the last of two kinds, or a single one not
    // followed by exactly three digits ("1,5" and "2.75" are decimals, "1,500" is not).
    let decimal = match (commas, dots) {
        (0, 0) => '.',
        (_, 0) | (0, _) => {
            let mark = if commas > 0 { ',' } else { '.' };
            let tail = digits.rsplit(mark).next().unwrap_or("");
            if commas + dots == 1 && tail.len() != 3 { mark } else if mark == ',' { '.' } else { ',' }
        }
        _ => if digits.rfind(',') > digits.rfind('.') { ',' } else { '.' },
    };
    let thousands = [',', '.'].into_iter().find(|&m| m != decimal && digits.contains(m));
    let decimals = digits.rsplit_once(decimal).map(|(_, d)| d.len()).unwrap_or(0);
    let plain: String = digits.chars().filter(|&c| Some(c) != thousands).map(|c| if c == decimal { '.' } else { c }).collect();
    Some(Amount { value: plain.parse().ok()?, before: before.to_string(), after: after.to_string(), decimals, thousands, decimal })
}

/// A bare whole number that reads as a year.
fn a_year(amount: &Amount) -> bool {
    let bare = amount.before.trim().is_empty() && amount.after.trim().is_empty() && amount.decimals == 0 && amount.thousands.is_none();
    bare && (1900.0..=2100.0).contains(&amount.value)
}

fn written(value: f64, like: &Amount) -> String {
    let fixed = format!("{:.*}", like.decimals, value);
    let (whole, frac) = fixed.split_once('.').map(|(w, f)| (w.to_string(), Some(f.to_string()))).unwrap_or((fixed.clone(), None));
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            if let Some(mark) = like.thousands {
                grouped.push(mark);
            }
        }
        grouped.push(c);
    }
    let number = match frac {
        Some(f) => format!("{grouped}{}{f}", like.decimal),
        None => grouped,
    };
    format!("{}{number}{}", like.before, like.after)
}

fn cells(line: &str) -> Option<Vec<&str>> {
    let t = line.trim();
    (t.starts_with('|') && t.ends_with('|') && t.len() > 1).then(|| t[1..t.len() - 1].split('|').collect())
}

fn is_subtotal(label: &str) -> bool {
    let l = label.to_lowercase();
    l.contains("subtotal") || l.contains("sub-total") || l.contains("sub total") || l.contains("base imponible")
}

/// "Total", "Weekly Total", "Total del viaje", "Suma": a short label with a word for it.
fn is_total(label: &str) -> bool {
    let l = label.trim().trim_matches('*').trim().to_lowercase();
    let words: Vec<&str> = l.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // "Subtotal" adds up only part of the rows above, so it is not checked.
    words.len() <= 4 && words.iter().any(|w| matches!(*w, "total" | "totals" | "totales" | "suma"))
}

/// Every cell of a "Total" row that is not the sum of the rows above it, with the sum
/// as it should be written: (row, column, text). `rows` are cells, label first.
fn wrong_totals(rows: &[Vec<String>]) -> Vec<(usize, usize, String)> {
    let mut fixes = Vec::new();
    let mut start = 0;
    for (n, row) in rows.iter().enumerate() {
        if row.is_empty() || !is_total(&row[0]) {
            continue;
        }
        for col in 1..row.len() {
            let Some(stated) = amount(&row[col]) else { continue };
            // Rounded shares may rightly add up to 99 or 101 %.
            if stated.after.contains('%') {
                continue;
            }
            // A subtotal is already the sum of the rows over it: counted once, through them.
            let parts: Vec<Option<Amount>> = rows[start..n].iter().filter(|r| !r.first().is_some_and(|l| is_subtotal(l))).map(|r| r.get(col).and_then(|c| amount(c))).collect();
            // Every row above has an amount here, written the same way, or nothing is touched.
            if parts.len() < 2 || parts.iter().any(|p| p.as_ref().is_none_or(|p| p.after.trim() != stated.after.trim() || p.before.trim() != stated.before.trim())) {
                continue;
            }
            // "2026" beside every expense is a year: the app wrote 8104 under four of them.
            if a_year(&stated) && parts.iter().flatten().all(a_year) {
                continue;
            }
            let sum: f64 = parts.iter().flatten().map(|p| p.value).sum();
            let tolerance = 0.5 * 10f64.powi(-(stated.decimals as i32));
            let close = |value: f64| (value - stated.value).abs() <= tolerance.max(0.005);
            // A price per unit totals as quantity times price: "2 | 3 €", "3 | 4 €" is 18 €.
            let rows_above: Vec<&Vec<String>> = rows[start..n].iter().filter(|r| !r.first().is_some_and(|l| is_subtotal(l))).collect();
            let times_another = (1..row.len()).filter(|&other| other != col).any(|other| {
                let products: Option<f64> = rows_above.iter().map(|r| Some(amount(r.get(other)?)?.value * amount(r.get(col)?)?.value)).sum();
                products.is_some_and(close)
            });
            if !close(sum) && !times_another {
                let fixed = written(sum, &stated);
                let bold = row[col].trim().starts_with("**");
                fixes.push((n, col, if bold { format!("**{fixed}**") } else { fixed }));
            }
        }
        start = n + 1;
    }
    fixes
}

/// A table card's rows, with a wrong total put right. True when one was.
fn card_checked(card: &mut serde_json::Value) -> bool {
    if card.get("type").and_then(|t| t.as_str()) != Some("table") {
        return false;
    }
    let Some(rows) = card.get_mut("rows").and_then(|r| r.as_array_mut()) else { return false };
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.as_array().map(|r| r.iter().map(|c| c.as_str().map(str::to_string).unwrap_or_else(|| c.to_string())).collect()).unwrap_or_default())
        .collect();
    let fixes = wrong_totals(&cells);
    for (row, col, text) in &fixes {
        rows[*row][*col] = text.clone().into();
    }
    !fixes.is_empty()
}

/// A table card tidied: a row repeated straight after itself kept once, and a title
/// that is a sentence ("Aquí tienes la tabla con los gastos del viaje y el total.")
/// cut to what the table is. True when anything changed.
fn card_tidied(card: &mut serde_json::Value) -> bool {
    if card.get("type").and_then(|t| t.as_str()) != Some("table") {
        return false;
    }
    let mut changed = false;
    if let Some(rows) = card.get_mut("rows").and_then(|r| r.as_array_mut()) {
        let before = rows.len();
        rows.dedup();
        changed |= rows.len() != before;
    }
    if let Some(title) = card.get("title").and_then(|t| t.as_str()) {
        const OPENERS: &[&str] = &[
            "aquí tienes la tabla con ", "aquí tienes la tabla de ", "aquí tienes una tabla con ", "aquí tienes una tabla de ", "aquí tienes ", "aqui tienes ", "te dejo la tabla con ",
            "te dejo la tabla de ", "here is the table of ", "here is a table of ", "here's a table of ", "here's the table of ", "here is the table with ", "here is ", "here's ",
        ];
        let lower = crate::text_safe::lower(&title);
        if let Some(opener) = OPENERS.iter().find(|o| lower.starts_with(*o)) {
            // Lower-casing kept the length (checked below), so the cut is at the same place.
            let rest = title.get(opener.len()..).filter(|_| lower.len() == title.len()).unwrap_or("").trim().trim_end_matches(['.', ':', '!']);
            let mut letters = rest.chars();
            if let Some(first) = letters.next() {
                card["title"] = format!("{}{}", first.to_uppercase(), letters.as_str()).into();
                changed = true;
            }
        }
    }
    changed
}

/// The text with every wrong "Total" row of every table put right, Markdown tables and
/// table cards alike, or None when all add up.
pub fn with_totals_checked(text: &str) -> Option<String> {
    let mut changed = false;
    // Table cards: <greencube_artifact>{"type":"table",…}</greencube_artifact>.
    let mut text = text.to_string();
    let (open, close) = ("<greencube_artifact>", "</greencube_artifact>");
    let mut from = 0;
    while let Some(at) = text[from..].find(open).map(|at| from + at + open.len()) {
        let Some(end) = text[at..].find(close).map(|end| at + end) else { break };
        if let Ok(mut card) = serde_json::from_str::<serde_json::Value>(text[at..end].trim()) {
            let tidied = card_tidied(&mut card);
            if card_checked(&mut card) | tidied {
                let written = card.to_string();
                text.replace_range(at..end, &written);
                changed = true;
                from = at + written.len();
                continue;
            }
        }
        from = end;
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    let mut i = 0;
    while i < lines.len() {
        // A table: header, separator, rows.
        let is_sep = |l: &str| cells(l).is_some_and(|c| c.iter().all(|x| x.trim().trim_matches(':').chars().all(|ch| ch == '-') && x.contains('-')));
        if cells(lines[i]).is_none() || i + 1 >= lines.len() || !is_sep(lines[i + 1]) {
            i += 1;
            continue;
        }
        let width = cells(lines[i]).map(|c| c.len()).unwrap_or(0);
        let mut rows: Vec<usize> = Vec::new();
        let mut j = i + 2;
        while j < lines.len() && cells(lines[j]).is_some_and(|c| c.len() == width) {
            rows.push(j);
            j += 1;
        }
        let table: Vec<Vec<String>> = rows.iter().map(|&r| cells(lines[r]).unwrap_or_default().iter().map(|c| c.to_string()).collect()).collect();
        let fixes = wrong_totals(&table);
        for (row, col, text) in fixes {
            let mut row_cells = table[row].clone();
            row_cells[col] = format!(" {text} ");
            // Several fixes in one row: start from what is already put right.
            if let Some(done) = cells(&out[rows[row]]) {
                for (k, cell) in done.iter().enumerate() {
                    if k != col {
                        row_cells[k] = cell.to_string();
                    }
                }
            }
            out[rows[row]] = format!("|{}|", row_cells.join("|"));
            changed = true;
        }
        i = j.max(i + 1);
    }
    changed.then(|| out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::with_totals_checked;

    #[test]
    fn a_wrong_total_is_added_up_again() {
        let t = "| Item | Cost |\n|---|---|\n| Rent | €1,200 |\n| Food | €350.50 |\n| **Total** | **€1,500.50** |";
        assert_eq!(with_totals_checked(t).unwrap(), "| Item | Cost |\n|---|---|\n| Rent | €1,200 |\n| Food | €350.50 |\n| **Total** | **€1,550.50** |");
        let es = "| Gasto | Euros |\n| :-- | --: |\n| Luz | 45,20 € |\n| Agua | 30,00 € |\n| Total | 70,20 € |";
        assert!(with_totals_checked(es).unwrap().ends_with("| Total | 75,20 € |"));
    }

    #[test]
    fn a_right_total_or_a_mixed_column_is_left_alone() {
        assert_eq!(with_totals_checked("| a | b |\n|---|---|\n| x | 2 |\n| y | 3 |\n| Total | 5 |"), None);
        // Units differ: no sum to compare.
        assert_eq!(with_totals_checked("| a | b |\n|---|---|\n| x | 2 kg |\n| y | 3 g |\n| Total | 9 kg |"), None);
        // A row with no number: not a column to add.
        assert_eq!(with_totals_checked("| a | b |\n|---|---|\n| x | 2 |\n| y | varies |\n| Total | 9 |"), None);
        // Years are not added up; amounts of that size are.
        assert_eq!(with_totals_checked("| a | year |\n|---|---|\n| x | 2026 |\n| y | 2026 |\n| Total | 2026 |"), None);
        assert!(with_totals_checked("| a | b |\n|---|---|\n| x | 2000 € |\n| y | 2010 € |\n| Total | 2026 € |").is_some());
        // Not a table.
        assert_eq!(with_totals_checked("Total: 9"), None);
    }

    #[test]
    fn a_table_card_total_is_added_up_again() {
        let reply = r#"Aquí está. <greencube_artifact>{"type":"table","title":"Viaje","columns":["Concepto","Coste"],"rows":[["Hotel","420 €"],["Vuelos","189,90 €"],["Total","600,90 €"]]}</greencube_artifact>"#;
        let fixed = with_totals_checked(reply).unwrap();
        assert!(fixed.contains(r#"["Total","609,90 €"]"#), "{fixed}");
        assert!(fixed.starts_with("Aquí está. <greencube_artifact>{") && fixed.ends_with("}</greencube_artifact>"));
        let right = r#"<greencube_artifact>{"type":"table","title":"T","columns":["a","b"],"rows":[["x","2"],["y","3"],["Total","5"]]}</greencube_artifact>"#;
        assert_eq!(with_totals_checked(right), None);
    }

    #[test]
    fn a_subtotal_is_not_counted_twice() {
        let t = "| a | b |\n|---|---|\n| Pan | 60 |\n| Leche | 40 |\n| Subtotal | 100 |\n| IVA | 21 |\n| Total | 121 |";
        assert_eq!(with_totals_checked(t), None);
        let wrong = "| a | b |\n|---|---|\n| Pan | 60 |\n| Leche | 40 |\n| Subtotal | 100 |\n| IVA | 21 |\n| Total | 131 |";
        assert!(with_totals_checked(wrong).unwrap().ends_with("| Total | 121 |"));
    }

    #[test]
    fn a_total_of_quantity_times_price_is_left_alone() {
        let t = "| Producto | Cantidad | Precio |\n|---|---|---|\n| Pan | 2 | 3 € |\n| Leche | 3 | 4 € |\n| Total | 5 | 18 € |";
        assert_eq!(with_totals_checked(t), None);
    }

    #[test]
    fn a_table_card_is_tidied() {
        let repeated = r#"<greencube_artifact>{"type":"table","title":"Aquí tienes la tabla con los gastos del viaje.","columns":["a","b"],"rows":[["x","2"],["y","3"],["Total","5"],["Total","5"],["Total","5"]]}</greencube_artifact>"#;
        let tidied = with_totals_checked(repeated).unwrap();
        assert_eq!(tidied.matches(r#"["Total","5"]"#).count(), 1, "{tidied}");
        assert!(tidied.contains(r#""title":"Los gastos del viaje""#), "{tidied}");
    }

    #[test]
    fn a_total_is_known_by_its_word() {
        for yes in ["Total", "**Weekly Total**", "Total del viaje", "Suma", "Grand total"] {
            assert!(super::is_total(yes), "{yes}");
        }
        for no in ["Subtotal", "Totally new item", "Rent", "Total cost of the furniture we bought last year"] {
            assert!(!super::is_total(no), "{no}");
        }
    }

    #[test]
    fn thousands_and_decimals_are_read_as_written() {
        let t = "| a | b |\n|---|---|\n| x | 1.500 |\n| y | 2.500 |\n| Total | 3.000 |";
        assert_eq!(with_totals_checked(t).unwrap(), "| a | b |\n|---|---|\n| x | 1.500 |\n| y | 2.500 |\n| Total | 4.000 |");
    }
}
