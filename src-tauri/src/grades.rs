//! Marks read from school reports by code, for questions about averages and how
//! they changed. Asked "the averages of both and the point change" about two report
//! PDFs, the engine quoted another student's comment and gave no numbers (Hector,
//! 11-11): the passages picked for the question skip short lines, and grade rows are
//! short. Here every line that reads "Subject ... number" is taken from the whole text,
//! and the sums are done by the app.

use crate::routing::normalize;

/// Whether a question is about marks: an average, a change, a comparison of grades.
pub fn asks_about_marks(question: &str) -> bool {
    let plain = format!(" {} ", normalize(question));
    let average = [" average", " averages", " media ", " medias ", " promedio", " mitjana", " moyenne", " nota media", " mean "].iter().any(|w| plain.contains(w));
    let change = [" change", " changes", " cambio", " diferencia", " difference", " compar", " progres", " evoluc", " mejor", " improv", " better", " worse", " peor", " subio", " bajo "]
        .iter()
        .any(|w| plain.contains(w));
    let marks = [" grade", " grades", " nota", " notas", " mark", " marks", " calific", " score", " scores", " point", " points", " punto", " puntos", " result"]
        .iter()
        .any(|w| plain.contains(w));
    average || (change && marks)
}

/// The marks in one document: (subject, mark), in order, each subject once.
pub fn marks_in(text: &str) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.chars().count() > 120 {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(at) = tokens.iter().position(|t| mark_value(t).is_some()) else { continue };
        let subject_words: Vec<&str> = tokens[..at].iter().copied().filter(|w| w.chars().any(char::is_alphabetic)).collect();
        // A subject is a name, not a sentence: one to six words before the mark.
        if subject_words.is_empty() || subject_words.len() > 6 {
            continue;
        }
        let subject = subject_words.join(" ").trim_matches(|c: char| !c.is_alphanumeric() && c != ')').to_string();
        if subject.chars().filter(|c| c.is_alphabetic()).count() < 3 {
            continue;
        }
        // Headings and page furniture with a number: "Page 1", "Semester 2", "Year 10".
        const NOT_SUBJECTS: &[&str] = &[
            "page", "pagina", "semester", "semestre", "term", "trimestre", "trimester", "year", "curso", "grade", "report", "informe", "unit", "unidad", "tema",
            "week", "semana", "day", "dia", "chapter", "class", "clase", "group", "grupo", "room", "aula", "no", "number", "numero", "level", "nivel",
            "autumn", "spring", "summer", "winter", "otono", "primavera", "evaluation", "evaluacion", "quarter",
        ];
        let first = normalize(&subject).split_whitespace().next().unwrap_or("").to_string();
        if NOT_SUBJECTS.contains(&first.as_str()) {
            continue;
        }
        let Some(value) = mark_value(tokens[at]) else { continue };
        let key = normalize(&subject);
        if !out.iter().any(|(s, _)| normalize(s) == key) {
            out.push((subject, value));
        }
    }
    // Marks on one scale only: 0-10 or 0-100, whichever most of them use.
    let small = out.iter().filter(|(_, v)| *v <= 10.0).count();
    let keep_small = small * 2 >= out.len();
    out.retain(|(_, v)| if keep_small { *v <= 10.0 } else { *v > 10.0 && *v <= 100.0 });
    out
}

/// A token that is a mark: 7, 7.5, 7,5, 85, 85%. Not a year, a date or a page.
fn mark_value(token: &str) -> Option<f64> {
    let t = token.trim_matches(|c: char| matches!(c, '(' | ')' | ':' | ';' | '|' | '*'));
    let t = t.strip_suffix('%').unwrap_or(t);
    if t.is_empty() || t.len() > 6 || !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') || t.starts_with(['.', ',']) {
        return None;
    }
    let value: f64 = t.replace(',', ".").parse().ok()?;
    (0.0..=100.0).contains(&value).then_some(value)
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The fact for the prompt: each document's marks and average, and the change per
/// subject between the first and the last document. None when fewer than two
/// marks are found in a document.
pub fn summary(question: &str, documents: &[(String, String)]) -> Option<String> {
    if !asks_about_marks(question) || documents.is_empty() {
        return None;
    }
    let read: Vec<(&str, Vec<(String, f64)>)> = documents.iter().map(|(name, text)| (name.as_str(), marks_in(text))).filter(|(_, m)| m.len() >= 2).collect();
    if read.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    for (name, marks) in &read {
        let average = marks.iter().map(|(_, v)| v).sum::<f64>() / marks.len() as f64;
        let list: Vec<String> = marks.iter().take(14).map(|(s, v)| format!("{s} {v}")).collect();
        parts.push(format!("{name}: {} (average {} over {} subjects)", list.join(", "), round(average), marks.len()));
    }
    if read.len() >= 2 {
        let (first, last) = (&read[0].1, &read[read.len() - 1].1);
        let changes: Vec<String> = last
            .iter()
            .filter_map(|(s, v)| first.iter().find(|(f, _)| normalize(f) == normalize(s)).map(|(_, before)| (s, before, v)))
            .map(|(s, before, after)| {
                let d = round(after - before);
                format!("{s} {before} -> {after} ({}{d})", if d > 0.0 { "+" } else { "" })
            })
            .collect();
        if !changes.is_empty() {
            let avg = |m: &[(String, f64)]| m.iter().map(|(_, v)| v).sum::<f64>() / m.len() as f64;
            let d = round(avg(last) - avg(first));
            parts.push(format!("change from {} to {}: {}; average {}{d}", read[0].0, read[read.len() - 1].0, changes.join(", "), if d > 0.0 { "+" } else { "" }));
        }
    }
    Some(format!(
        "[Marks read by the app from the documents, line by line (use these numbers; say if a subject looks misread): {}]",
        parts.join(". ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_averages_and_changes() {
        let autumn = "Autumn Report 2022\nHector GRAS OLMOS\nMathematics 7.5\nEnglish 6\nComputer Studies 8\nHe is a very motivated student and works hard in class every day.\nPage 1";
        let spring = "Semester 2 2022\nMathematics 8\nEnglish 6,5\nComputer Studies 7\n";
        let docs = vec![("autumn.pdf".to_string(), autumn.to_string()), ("semester2.pdf".to_string(), spring.to_string())];
        let fact = summary("tell me the averages of both and the point change", &docs).expect("fact");
        assert!(fact.contains("Mathematics 7.5") && fact.contains("average 7.17 over 3 subjects"), "{fact}");
        assert!(fact.contains("Mathematics 7.5 -> 8 (+0.5)") && fact.contains("Computer Studies 8 -> 7 (-1)"), "{fact}");
        assert!(!fact.contains("2022") && !fact.contains("Page"), "{fact}");
        assert!(summary("what is dembow", &docs).is_none());
        assert!(asks_about_marks("¿cuál es su nota media?"));
        assert!(!asks_about_marks("tell me this student's progression"));
    }
}
