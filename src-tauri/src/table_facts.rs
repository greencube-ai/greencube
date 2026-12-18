//! Sums over an attached table done by the app. Asked about a grade sheet and a
//! household budget, Cube 4B read the right numbers and added them up wrong: groceries
//! 6,774 instead of 7,174, savings 6,300 instead of 6,800, "highest in July, 139" when
//! January had 161 (robot files test, 14 Nov). Here the table is read from its text
//! (CSV, or an .xlsx read as rows), the row or column the question names is found, rows
//! are kept to the values it mentions ("term 2"), and the totals, averages, highest and
//! lowest, counts over a threshold, missing cells and changes between two values of a
//! column are worked out. The engine gets the numbers.

use crate::routing::normalize;

struct Table {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn cells(line: &str) -> Vec<String> {
    // One delimiter a line: a Word table's tabs ("Design<TAB>12,500"), else the commoner
    // of semicolons and commas.
    let delimiter = if line.contains('\t') {
        '\t'
    } else if line.matches(';').count() > line.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if quoted {
            if c == '"' && chars.get(i + 1) == Some(&'"') {
                cell.push('"');
                i += 1;
            } else if c == '"' {
                quoted = false;
            } else {
                cell.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == delimiter {
            out.push(cell.trim().to_string());
            cell.clear();
        } else {
            cell.push(c);
        }
        i += 1;
    }
    out.push(cell.trim().to_string());
    out
}

fn number(cell: &str) -> Option<f64> {
    let mut t = cell.trim().to_string();
    for unit in ["EUR", "USD", "GBP", "eur", "usd", "€", "$", "£", "%"] {
        t = t.trim_start_matches(unit).trim_end_matches(unit).trim().to_string();
    }
    let t = t.replace(' ', "");
    if t.is_empty() || !t.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') {
        return None;
    }
    if let Ok(n) = t.parse::<f64>() {
        return Some(n);
    }
    // Thousands written with a separator: "52,300", "1,250.50"; "52.300", "1.250,50".
    let grouped = |sep: char| {
        let whole = t.split(if sep == ',' { '.' } else { ',' }).next().unwrap_or("");
        let parts: Vec<&str> = whole.split(sep).collect();
        parts.len() >= 2 && parts[0].len() <= 3 && !parts[0].is_empty() && parts[1..].iter().all(|p| p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
    };
    if grouped(',') {
        return t.replace(',', "").parse().ok();
    }
    if grouped('.') {
        return t.replace('.', "").replace(',', ".").parse().ok();
    }
    // A decimal comma: "7,5".
    (t.matches(',').count() == 1 && !t.contains('.')).then(|| t.replace(',', ".").parse().ok()).flatten()
}

/// The tables in a text: runs of three or more lines with the same number of cells
/// (two or more), the first of them with words being the header.
fn tables_in(text: &str) -> Vec<Table> {
    let mut out = Vec::new();
    let mut run: Vec<Vec<String>> = Vec::new();
    let flush = |run: &mut Vec<Vec<String>>, out: &mut Vec<Table>| {
        if run.len() >= 3 {
            let header_at = run.iter().position(|r| r.iter().filter(|c| number(c).is_none() && !c.is_empty()).count() * 2 >= r.len()).unwrap_or(0);
            let header = run[header_at].clone();
            let rows: Vec<Vec<String>> = run[header_at + 1..].to_vec();
            if rows.len() >= 2 {
                out.push(Table { header, rows });
            }
        }
        run.clear();
    };
    for line in text.lines() {
        let row = cells(line);
        // A section name on its own line ("INCOME", "EXPENSES") is part of the table: it
        // split a budget so its Mortgage row was taken for the header (14 Nov).
        if row.len() == 1 && !row[0].is_empty() && !run.is_empty() && row[0].chars().count() <= 40 {
            continue;
        }
        if row.len() < 3 {
            flush(&mut run, &mut out);
            continue;
        }
        if let Some(first) = run.first() {
            if (first.len() as isize - row.len() as isize).abs() > 1 {
                flush(&mut run, &mut out);
            }
        }
        run.push(row);
    }
    flush(&mut run, &mut out);
    out
}

/// How a cell's words and a question's words meet: whole word, or the first five
/// letters of a longer one ("maths" / "Mathematics").
fn named(cell: &str, words: &[String]) -> bool {
    // The unit in brackets is not the name: "Cost (EUR)" is "Cost".
    let cell = match cell.find('(') {
        Some(at) if at > 0 => &cell[..at],
        _ => cell,
    };
    let cell_words: Vec<String> = normalize(cell).split_whitespace().map(str::to_string).collect();
    if cell_words.is_empty() {
        return false;
    }
    let one = |cw: &str, w: &str| cw == w || (cw.len() >= 5 && w.len() >= 4 && (cw.starts_with(w) || w.starts_with(&cw[..4.min(cw.len())]) && cw.starts_with(&w[..4.min(w.len())])));
    // Every word of a short cell ("Term 2", "Sara Lindqvist") must be named; of a long
    // one, the first.
    // "t2" for "Term 2": a single letter stands for a word when the cell's number is
    // named with it.
    let number_named = cell_words.iter().any(|cw| cw.chars().all(|c| c.is_ascii_digit()) && words.iter().any(|w| w == cw));
    let initial = |cw: &str, w: &str| number_named && w.len() == 1 && cw.len() > 1 && cw.starts_with(w);
    if cell_words.len() <= 3 {
        cell_words.iter().all(|cw| words.iter().any(|w| one(cw, w) || initial(cw, w)))
    } else {
        // A long name ("Transfer to savings account"): one of its longer words.
        cell_words.iter().filter(|cw| cw.len() >= 5).any(|cw| words.iter().any(|w| one(cw, w)))
    }
}

fn shown(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r == r.trunc() { format!("{}", r as i64) } else { format!("{r}") }
}

/// The facts for the prompt, or None when the question names nothing in a table.
/// Money in and out of a budget table (a column of kinds, "gasto"/"ingreso" or "expense"/"income", and an
/// amount): totals, the balance and where most goes, worked out by the app, and the total without what
/// they leave out ("sin contar lo de la hucha"). "¿cuánto me he gastado este mes y en qué se me va más el
/// dinero?" summed the right 21 amounts to 974,83 for 1.123,37 (hater set X042, m55, 30 Nov).
pub fn money_summary(question: &str, documents: &[(String, String)]) -> Option<String> {
    let plain = format!(" {} ", normalize(question));
    const ASK: &[&str] = &[
        " gast", " spent", " spend", " expens", " cuanto", " how much", " quant", " dinero", " money", " diners", " ingres", " income", " balance", " saldo", " ahorr",
        " savings", " se me va", " where my money", " budget", " presupuesto", " pressupost", " despes", " earn", " gano", " guanye",
    ];
    const LEAVE: &[&str] = &[" sin contar ", " not counting ", " without ", " excluding ", " except ", " excepto ", " sense comptar ", " apart from ", " quitando ", " menos lo ", " sin lo "];
    const FILLER: &[&str] = &["contar", "counting", "comptar", "the", "that", "this", "eso", "esto", "aixo"];
    let left_out: Vec<String> = LEAVE
        .iter()
        .find_map(|m| plain.find(m).map(|at| plain[at + m.len()..].split_whitespace().filter(|w| w.chars().count() >= 4 && !FILLER.contains(w)).map(str::to_string).collect::<Vec<_>>()))
        .unwrap_or_default();
    // "¿y sin contar lo de la hucha?" after the totals: leaving something out is a money question too.
    if !ASK.iter().any(|w| plain.contains(w)) && left_out.is_empty() {
        return None;
    }
    let mut facts: Vec<String> = Vec::new();
    for (_, text) in documents {
        for table in tables_in(text) {
            let h: Vec<String> = table.header.iter().map(|c| normalize(c)).collect();
            let col = |names: &[&str]| h.iter().position(|c| names.iter().any(|n| c.starts_with(n)));
            let (Some(kind), Some(amount)) = (col(&["tipo", "type", "kind", "tipus"]), col(&["importe", "amount", "cantidad", "import", "eur", "euros", "valor", "value"])) else {
                continue;
            };
            let category = col(&["categoria", "category", "categorie"]);
            let concept = col(&["concepto", "concept", "description", "descripcion", "detalle", "detail", "concepte"]);
            let comma = table.rows.iter().filter_map(|r| r.get(amount)).any(|v| v.contains(',') && !v.contains('.'));
            let money = |v: f64| {
                let s = format!("{:.2}", v.abs());
                let (whole, cents) = s.split_once('.').unwrap_or((&s, "00"));
                let mut grouped = String::new();
                for (i, c) in whole.chars().enumerate() {
                    if i > 0 && (whole.len() - i) % 3 == 0 {
                        grouped.push(if comma { '.' } else { ',' });
                    }
                    grouped.push(c);
                }
                format!("{}{grouped}{}{cents}", if v < 0.0 { "-" } else { "" }, if comma { ',' } else { '.' })
            };
            let kind_of = |r: &Vec<String>| normalize(r.get(kind).map(String::as_str).unwrap_or(""));
            let is_out = |k: &str| ["gasto", "expense", "despesa", "spend", "cargo", "pago", "outgoing"].iter().any(|w| k.starts_with(w));
            let is_in = |k: &str| ["ingreso", "income", "ingres", "abono", "cobro", "incoming"].iter().any(|w| k.starts_with(w)) || k == "in";
            let rows: Vec<(&Vec<String>, f64)> = table.rows.iter().filter_map(|r| r.get(amount).and_then(|v| number(v)).map(|v| (r, v))).collect();
            let outs: Vec<&(&Vec<String>, f64)> = rows.iter().filter(|(r, _)| is_out(&kind_of(r))).collect();
            let ins: Vec<&(&Vec<String>, f64)> = rows.iter().filter(|(r, _)| is_in(&kind_of(r))).collect();
            if outs.is_empty() {
                continue;
            }
            let out_word = outs[0].0.get(kind).cloned().unwrap_or_default();
            let spent: f64 = outs.iter().map(|(_, v)| v.abs()).sum();
            let mut line = format!("{out_word} total {} over {} rows", money(spent), outs.len());
            if !ins.is_empty() {
                let in_word = ins[0].0.get(kind).cloned().unwrap_or_default();
                let earned: f64 = ins.iter().map(|(_, v)| v.abs()).sum();
                line.push_str(&format!("; {in_word} total {}; balance {}", money(earned), money(earned - spent)));
            }
            if let Some(c) = category {
                let mut by: Vec<(String, f64)> = Vec::new();
                for (r, v) in &outs {
                    let name = r.get(c).cloned().unwrap_or_default();
                    match by.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, total)) => *total += v.abs(),
                        None => by.push((name, v.abs())),
                    }
                }
                by.sort_by(|a, b| b.1.total_cmp(&a.1));
                // Every category, biggest first: with only the top 3, "how much did I spend on going out" (Ocio, 4th)
                // was summed by the engine to 73,24 for 52,79 (angles set A13, m59, 1 Dec).
                let top: Vec<String> = by.iter().take(14).map(|(n, v)| format!("{n} {}", money(*v))).collect();
                line.push_str(&format!("; most {out_word} by {}: {}", table.header[c], top.join(", ")));
                // A category named ("cuánto me gasté en comida"): its own total and rows. The engine added a USB cable
                // to the food (set j, Qwen, m55, 30 Nov).
                for (n, v) in &by {
                    let nn = normalize(n);
                    let said = nn.chars().count() >= 3 && (plain.contains(&format!(" {nn}")) || crate::files_agent::same_in_other_languages(&nn).iter().any(|o| plain.contains(&format!(" {o}"))));
                    if said {
                        let rows_of: Vec<String> = outs
                            .iter()
                            .filter(|(r, _)| r.get(c).is_some_and(|x| x == n))
                            .map(|(r, v)| format!("{} {}", concept.and_then(|cc| r.get(cc).cloned()).unwrap_or_default(), money(v.abs())))
                            .collect();
                        line.push_str(&format!("; {n} total {} over {} rows: {}", money(*v), rows_of.len(), rows_of.join(", ")));
                    }
                }
            }
            if !left_out.is_empty() {
                let matches = |r: &Vec<String>| {
                    let said = normalize(&[category, concept].iter().flatten().filter_map(|&c| r.get(c).cloned()).collect::<Vec<_>>().join(" "));
                    left_out.iter().any(|w| said.contains(w.as_str()) || crate::files_agent::same_in_other_languages(w).iter().any(|o| said.contains(o)))
                };
                let skipped: Vec<&&(&Vec<String>, f64)> = outs.iter().filter(|(r, _)| matches(r)).collect();
                if !skipped.is_empty() {
                    let gone: f64 = skipped.iter().map(|(_, v)| v.abs()).sum();
                    let what: Vec<String> = skipped.iter().map(|(r, v)| format!("{} {}", concept.and_then(|c| r.get(c).cloned()).unwrap_or_default(), money(v.abs()))).collect();
                    line.push_str(&format!("; without {}: {out_word} total {}", what.join(", "), money(spent - gone)));
                }
            }
            facts.push(line);
        }
    }
    (!facts.is_empty()).then(|| format!("[Worked out by the app from the table (use these numbers): {}]", facts.join(". ")))
}

pub fn summary(question: &str, documents: &[(String, String)]) -> Option<String> {
    let plain = normalize(question);
    // "t3" is "term 3": a letter and a number run together.
    let mut words: Vec<String> = Vec::new();
    for w in plain.split_whitespace() {
        let (letters, digits): (String, String) = w.chars().partition(|c| c.is_alphabetic());
        if letters.len() == 1 && !digits.is_empty() && w.starts_with(|c: char| c.is_alphabetic()) {
            words.push(letters);
            words.push(digits);
        } else {
            words.push(w.to_string());
        }
    }
    // What is left out is not what is asked about: "the most money, not counting savings"
    // matched the savings row and gave its numbers (14 Nov). The words after go unread.
    let mut left_out: Vec<String> = Vec::new();
    for marker in [["not", "counting"], ["excluding", ""], ["except", ""], ["apart", "from"], ["sin", "contar"], ["excepto", ""], ["without", ""], ["salvo", ""]] {
        if let Some(at) = words.windows(2).position(|w| w[0] == marker[0] && (marker[1].is_empty() || w[1] == marker[1])).or_else(|| (marker[1].is_empty() && words.last().is_some_and(|w| w == marker[0])).then(|| words.len() - 1)) {
            let skip = if marker[1].is_empty() { 1 } else { 2 };
            left_out = words[(at + skip).min(words.len())..].to_vec();
            words.truncate(at);
        }
    }
    // A table's own total row is not one of its lines: "TOTAL 220,495" was the biggest
    // "cost" in a project budget (14 Nov).
    let is_total = |label: &str| {
        let l = normalize(label);
        l == "total" || l == "totals" || l == "sum" || l == "suma" || l.starts_with("total ") || l.starts_with("grand total") || l.starts_with("subtotal")
    };
    let has = |list: &[&str]| list.iter().any(|w| words.iter().any(|x| x == w));
    let padded = format!(" {plain} ");
    let asks_total = has(&["total", "sum", "altogether", "overall", "spend", "spent", "suma", "gastamos", "gastado", "en", "total"]) && (has(&["total", "sum", "altogether"]) || padded.contains(" this year") || padded.contains(" whole year") || padded.contains(" in total"));
    let asks_any = asks_total
        || has(&["average", "avg", "mean", "media", "promedio", "mitjana", "moyenne", "highest", "lowest", "most", "least", "best", "worst", "max", "min", "biggest", "smallest", "top", "bottom", "how", "many", "missing", "blank", "empty", "improved", "down", "up", "dropped", "rose", "fell", "change"]);
    if !asks_any {
        return None;
    }
    let mut facts: Vec<String> = Vec::new();
    for (name, text) in documents {
        for table in tables_in(text) {
            let header = &table.header;
            let numeric_cols: Vec<usize> = (0..header.len()).filter(|&c| table.rows.iter().filter(|r| r.get(c).and_then(|v| number(v)).is_some()).count() * 2 >= table.rows.len()).collect();
            let label_cols: Vec<usize> = (0..header.len()).filter(|c| !numeric_cols.contains(c)).collect();
            let mut cols_named: Vec<usize> = numeric_cols.iter().copied().filter(|&c| named(&header[c], &words)).collect();
            // A table of one number column, named by a word of its header ("biggest cost in
            // the budget" for "Budget line | Amount (EUR)"): that column.
            let table_named = header.iter().any(|h| normalize(h).split_whitespace().any(|hw| hw.len() >= 5 && words.iter().any(|w| w == hw || (w.len() >= 5 && hw.starts_with(&w[..5])))))
                || (!left_out.is_empty() && table.rows.iter().any(|r| r.first().is_some_and(|l| named(l, &left_out))) && table.rows.iter().any(|r| r.first().is_some_and(|l| is_total(l))));
            if cols_named.is_empty() && numeric_cols.len() == 1 && table_named {
                cols_named.push(numeric_cols[0]);
            }
            // Values the question names in a label column ("Term 2", "Sara Lindqvist").
            let filters: Vec<(usize, String)> = label_cols
                .iter()
                .flat_map(|&c| {
                    let mut values: Vec<String> = table.rows.iter().filter_map(|r| r.get(c).cloned()).filter(|v| !v.is_empty()).collect();
                    values.sort();
                    values.dedup();
                    values.into_iter().filter(|v| named(v, &words)).map(move |v| (c, v))
                })
                .collect();
            let first_label = label_cols.first().copied().unwrap_or(0);
            let entity_named = filters.iter().any(|(c, _)| *c == first_label);
            let asks_missing = has(&["missing", "blank", "empty", "falta", "faltan", "vacia", "vacias"]);
            if cols_named.is_empty() && filters.is_empty() && !asks_missing {
                continue;
            }
            // Two values named in one column ("term 1 and term 3"): a change between them.
            let by_col = |c: usize| filters.iter().filter(|(fc, _)| *fc == c).map(|(_, v)| v.clone()).collect::<Vec<_>>();
            let pair_col = label_cols.iter().copied().find(|&c| by_col(c).len() == 2);
            let keep = |row: &Vec<String>, skip: Option<usize>| {
                label_cols.iter().all(|&c| {
                    let wanted = by_col(c);
                    Some(c) == skip || wanted.is_empty() || row.get(c).is_some_and(|v| wanted.contains(v))
                })
            };
            let label_of = |row: &Vec<String>| row.get(first_label).cloned().unwrap_or_default();
            let mut lines: Vec<String> = Vec::new();
            if let Some(pc) = pair_col {
                let pair = by_col(pc);
                let (a, b) = if text.find(&pair[0]) <= text.find(&pair[1]) { (pair[0].clone(), pair[1].clone()) } else { (pair[1].clone(), pair[0].clone()) };
                let cols: Vec<usize> = if cols_named.is_empty() { numeric_cols.clone() } else { cols_named.clone() };
                let mut changes: Vec<(f64, String)> = Vec::new();
                let entities: Vec<String> = {
                    let mut e: Vec<String> = table.rows.iter().filter(|r| keep(r, Some(pc))).map(label_of).collect();
                    e.sort();
                    e.dedup();
                    e
                };
                for entity in &entities {
                    let at = |value: &str| table.rows.iter().find(|r| keep(r, Some(pc)) && label_of(r) == *entity && r.get(pc).is_some_and(|v| v == value));
                    let (Some(ra), Some(rb)) = (at(&a), at(&b)) else { continue };
                    for &c in &cols {
                        if let (Some(x), Some(y)) = (ra.get(c).and_then(|v| number(v)), rb.get(c).and_then(|v| number(v))) {
                            let who = if entities.len() > 1 && cols.len() > 1 { format!("{entity} {}", header[c]) } else if entities.len() > 1 { entity.clone() } else { header[c].clone() };
                            changes.push((y - x, format!("{who} {} -> {} ({}{})", shown(x), shown(y), if y >= x { "+" } else { "" }, shown(y - x))));
                        }
                    }
                }
                if changes.len() >= 2 {
                    changes.sort_by(|p, q| p.0.total_cmp(&q.0));
                    lines.push(format!("from {a} to {b}: biggest drop {}; biggest rise {}", changes[0].1, changes[changes.len() - 1].1));
                } else if let Some((_, c)) = changes.first() {
                    lines.push(format!("from {a} to {b}: {c}"));
                }
            }
            let rows: Vec<&Vec<String>> = table.rows.iter().filter(|r| keep(r, None)).collect();
            if lines.is_empty() && !rows.is_empty() {
                // A column named: over the rows kept. A row named and no column: across it.
                let across_row = cols_named.is_empty() && rows.len() <= 3;
                let series: Vec<(String, f64)> = if across_row {
                    rows.iter().flat_map(|r| numeric_cols.iter().filter_map(move |&c| r.get(c).and_then(|v| number(v)).map(|v| (header[c].clone(), v)))).collect()
                } else {
                    let c = cols_named.first().copied().or_else(|| (numeric_cols.len() == 1).then(|| numeric_cols[0]));
                    match c {
                        Some(c) => rows.iter().filter(|r| !is_total(&label_of(r))).filter_map(|r| r.get(c).and_then(|v| number(v)).map(|v| (label_of(r), v))).collect(),
                        None => Vec::new(),
                    }
                };
                // "without the contingency": the table's total less that row.
                if !left_out.is_empty() && !across_row {
                    if let Some(c) = cols_named.first().copied() {
                        let total_row = table.rows.iter().find(|r| is_total(&label_of(r))).and_then(|r| r.get(c).and_then(|v| number(v)).map(|v| (label_of(r), v)));
                        let left = table.rows.iter().find(|r| !is_total(&label_of(r)) && named(&label_of(r), &left_out)).and_then(|r| r.get(c).and_then(|v| number(v)).map(|v| (label_of(r), v)));
                        if let (Some((tl, t)), Some((ll, l))) = (total_row, left) {
                            lines.push(format!("{tl} {} without {ll} {} = {}", shown(t), shown(l), shown(t - l)));
                        }
                    }
                }
                if series.len() >= 2 {
                    let total: f64 = series.iter().map(|(_, v)| v).sum();
                    let (hi, lo) = series.iter().fold((&series[0], &series[0]), |(h, l), s| (if s.1 > h.1 { s } else { h }, if s.1 < l.1 { s } else { l }));
                    let what = if across_row {
                        rows.iter().map(|r| label_of(r)).collect::<Vec<_>>().join(" / ")
                    } else {
                        let kept: Vec<String> = filters.iter().map(|(_, v)| v.clone()).collect();
                        format!("{}{}", cols_named.first().map(|&c| header[c].clone()).unwrap_or_default(), if kept.is_empty() { String::new() } else { format!(" ({})", kept.join(", ")) })
                    };
                    let mut line = format!(
                        "{what}: total {} over {} values; average {}; highest {} {}; lowest {} {}",
                        shown(total),
                        series.len(),
                        shown(total / series.len() as f64),
                        hi.0,
                        shown(hi.1),
                        lo.0,
                        shown(lo.1)
                    );
                    // "9 or more", "at least 8", "above 7", "under 5".
                    let threshold = words.windows(3).find_map(|w| {
                        let n = w[0].parse::<f64>().ok();
                        match (n, w[1].as_str(), w[2].as_str()) {
                            (Some(n), "or", "more" | "above" | "higher" | "over") => Some((n, true, true)),
                            (Some(n), "or", "less" | "below" | "lower" | "under") => Some((n, false, true)),
                            _ => None,
                        }
                    }).or_else(|| words.windows(2).find_map(|w| {
                        let n = w[1].parse::<f64>().ok()?;
                        match w[0].as_str() {
                            "above" | "over" | "than" => Some((n, true, false)),
                            "below" | "under" => Some((n, false, false)),
                            "least" => Some((n, true, true)),
                            _ => None,
                        }
                    }));
                    if let Some((n, up, inclusive)) = threshold {
                        let hits: Vec<&(String, f64)> = series.iter().filter(|(_, v)| match (up, inclusive) { (true, true) => *v >= n, (true, false) => *v > n, (false, true) => *v <= n, (false, false) => *v < n }).collect();
                        line.push_str(&format!("; {} with {} {}: {}", hits.len(), if up { if inclusive { "at least" } else { "more than" } } else if inclusive { "at most" } else { "less than" }, shown(n), hits.iter().map(|(l, v)| format!("{l} {}", shown(*v))).collect::<Vec<_>>().join(", ")));
                    }
                    lines.push(line);
                }
            }
            if asks_missing {
                let gaps: Vec<String> = table
                    .rows
                    .iter()
                    .filter(|r| keep(r, None))
                    .flat_map(|r| numeric_cols.iter().filter(move |&&c| r.get(c).map_or(true, |v| v.trim().is_empty())).map(move |&c| format!("{} {}", r.iter().take_while(|v| number(v).is_none()).cloned().collect::<Vec<_>>().join(" "), header[c])))
                    .collect();
                lines.push(if gaps.is_empty() { "no empty cells".to_string() } else { format!("empty cells: {}", gaps.join(", ")) });
            }
            if entity_named && lines.is_empty() {
                continue;
            }
            for line in lines {
                facts.push(format!("{name}: {line}"));
            }
        }
    }
    (!facts.is_empty()).then(|| format!("[Worked out by the app from the table (use these numbers): {}]", facts.join(". ")))
}

#[cfg(test)]
mod money_tests {
    const CSV: &str = "fecha;tipo;categoria;concepto;importe_EUR\n02/11/2026;ingreso;Trabajo;Nómina;486,40\n02/11/2026;gasto;Vivienda;Alquiler;590,00\n04/11/2026;gasto;Comida;Mercadona;46,35\n05/11/2026;ingreso;Familia;Transferencia mamá;150,00\n21/11/2026;gasto;Comida;Just Eat pizza;18,45\n22/11/2026;gasto;Ahorro;Hucha viaje Granada;50,00\n";

    #[test]
    fn budget_totals_balance_and_left_out() {
        let docs = vec![("Your files.txt".to_string(), format!("--- presupuesto.csv ---\n{CSV}"))];
        let facts = super::money_summary("¿cuánto me he gastado este mes y en qué se me va más el dinero?", &docs).unwrap();
        assert!(facts.contains("gasto total 704,80 over 4 rows"), "{facts}");
        assert!(facts.contains("ingreso total 636,40; balance -68,40"), "{facts}");
        assert!(facts.contains("Vivienda 590,00, Comida 64,80"), "{facts}");
        let without = super::money_summary("¿y sin contar lo de la hucha?", &docs).unwrap();
        assert!(without.contains("without Hucha viaje Granada 50,00: gasto total 654,80"), "{without}");
        assert!(super::money_summary("what is the capital of France?", &docs).is_none());
        let food = super::money_summary("cuanto me gaste en comida este mes", &docs).unwrap();
        assert!(food.contains("Comida total 64,80 over 2 rows: Mercadona 46,35, Just Eat pizza 18,45"), "{food}");
    }
}

#[cfg(test)]
mod tests {
    use super::summary;

    const BUDGET: &str = "Family budget 2025 (EUR)\nCategory,Jan,Feb,Mar,Apr\nRent,700,700,700,700\nFood,410,395,430,388\nHeating,120,95,60,40\nSavings,100,0,250,150\n";
    const MARKS: &str = "Student,Term,Maths,Biology,Drawing\nAnna Berg,Term 1,7.5,6,8\nLuis Pardo,Term 1,5,7.5,6.5\nKai Moto,Term 1,9,8,\nAnna Berg,Term 2,6,6.5,8.5\nLuis Pardo,Term 2,6.5,7,7\nKai Moto,Term 2,9.5,8.5,9\n";

    #[test]
    fn row_and_column_sums_are_the_apps() {
        let docs = vec![("budget.csv".to_string(), BUDGET.to_string())];
        let fact = summary("how much did we spend on food in total?", &docs).expect("fact");
        assert!(fact.contains("Food: total 1623 over 4 values") && fact.contains("highest Mar 430") && fact.contains("lowest Apr 388"), "{fact}");
        let fact = summary("which month was heating highest", &docs).expect("fact");
        assert!(fact.contains("highest Jan 120"), "{fact}");
        let marks = vec![("marks.xlsx".to_string(), MARKS.to_string())];
        let fact = summary("what's the class average in biology for term 2?", &marks).expect("fact");
        assert!(fact.contains("Biology (Term 2): total 22 over 3 values; average 7.33") && fact.contains("highest Kai Moto 8.5"), "{fact}");
        let fact = summary("avg of all subjects for luis pardo t2?", &marks).expect("fact");
        assert!(fact.contains("average 6.83"), "{fact}");
        let fact = summary("how many got 9 or more in maths in term 2", &marks).expect("fact");
        assert!(fact.contains("1 with at least 9: Kai Moto 9.5"), "{fact}");
        let fact = summary("which subject went down the most for anna berg from term 1 to term 2", &marks).expect("fact");
        assert!(fact.contains("biggest drop Maths 7.5 -> 6 (-1.5)"), "{fact}");
        let fact = summary("who is missing grades?", &marks).expect("fact");
        assert!(fact.contains("Kai Moto Term 1 Drawing"), "{fact}");
        assert!(summary("what is this file about?", &marks).is_none(), "nothing to work out");
        let fact = summary("which month did heating cost the most, not counting food", &docs).expect("fact");
        assert!(fact.contains("Heating") && !fact.contains("Food"), "{fact}");
        assert!(summary("which month had the most spending, excluding food?", &docs).is_none(), "only the left-out row was named");
        // A Word table: tab-separated, thousands with a comma, a unit in the header.
        let word = "Item\tCost (EUR)\t\nDesign\t12,500\t\nInstallation\t52,300\t\nPlants\t8,750\t\nMaintenance\t1,250.50\t\n";
        let fact = summary("what's the biggest single cost?", &[("proposal.docx".to_string(), word.to_string())]).expect("fact");
        assert!(fact.contains("highest Installation 52300") && fact.contains("total 74800.5"), "{fact}");
        assert_eq!(super::number("7,5"), Some(7.5));
        assert_eq!(super::number("EUR 1.250,50"), Some(1250.5));
        assert_eq!(super::number("Term 2"), None);
        // A two-column budget with a total row: the total is not a line, and "without X" is
        // the total less X.
        let plan = "Budget line\tAmount (EUR)\t\nSurveys\t18,500\t\nInstallation labour\t52,300\t\nPlants\t38,750\t\nContingency (10%)\t10,955\t\nTOTAL\t120,505\t\n";
        let docs = [("plan.docx".to_string(), plan.to_string())];
        let fact = summary("what's the biggest single cost in the budget?", &docs).expect("fact");
        assert!(fact.contains("highest Installation labour 52300") && !fact.contains("highest TOTAL"), "{fact}");
        let fact = summary("how much is the project without the contingency?", &docs).expect("fact");
        assert!(fact.contains("TOTAL 120505 without Contingency (10%) 10955 = 109550"), "{fact}");
        assert!(summary("how much is rent in Madrid these days?", &[("notes.txt".to_string(), "Rent is high.\nFood is cheap.".to_string())]).is_none(), "no table");
    }
}
