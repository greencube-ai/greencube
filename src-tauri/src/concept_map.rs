//! A concept map drawn by code: the topic in the middle and its key ideas
//! around it, each with a few words under it. The drawing every teacher uses
//! for a topic that is not a process, a curve or a labelled object. It is the
//! one that is always possible, so a visual asked for is never answered with
//! none: "can u not make diagrams?" got "As a text-based model, I cannot
//! directly generate visual diagrams" (Hector, 2026-11-06). Like flowcharts
//! (see `flow`): the engine fills a short form after its answer, code checks
//! it and the screen lays it out.

use serde_json::{json, Value};

/// The form: a title, the topic in the middle, and three to six ideas with up
/// to two short points each. Flat and short, as small engines fill short forms
/// best; no example in it, so nothing to copy.
pub const FORM_GRAMMAR: &str = r#"root ::= "{\"type\":\"map\",\"title\":" text ",\"centre\":" text ",\"branches\":[" branch "," branch "," branch ("," branch){0,3} "]}" "</greencube_artifact>"
branch ::= "{\"label\":" label ",\"points\":[" point ("," point)? "]}"
text ::= "\"" letter [^"\\\n{}\[\]<]{1,50} "\""
label ::= "\"" letter [^"\\\n{}\[\]<]{1,44} "\""
point ::= "\"" letter [^"\\\n{}\[\]<]{2,64} "\""
letter ::= [a-zA-Z0-9\u00BF\u00A1\u00C0-\u024F\u0370-\u1FFF\u3040-\uFFDC]
"#;

/// Room for the form, in tokens: six ideas with two points each, in Spanish.
pub const FORM_ROOM: u32 = 420;

/// A point the form cut at its length: "Transfer of electrons between a metal and a non-metal. The atoms'" (Cube 4B,
/// enemy set, m75, 6 Dec). Its last whole sentence, or without the word that was cut.
fn whole_point(point: &str) -> String {
    if point.chars().count() < 60 || point.ends_with(['.', '!', '?', ')']) {
        return point.to_string();
    }
    if let Some(at) = point.rfind(". ").filter(|&at| at >= 12) {
        return point[..at].to_string();
    }
    point.rsplit_once(' ').map(|(kept, _)| kept.trim_end_matches([',', ';', ':', ' ', '-']).to_string()).unwrap_or_else(|| point.to_string())
}

fn clean(text: &str) -> String {
    // List numbering ("1.", "2)", "- ", "• ") goes; a year or a number that is the
    // label stays: labels like "2019" were emptied and the map dropped (Qwen, 2026-11-07).
    let text = text.trim().trim_start_matches(['-', '–', '•', '*', '·', ' ']);
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let text = match text[digits..].chars().next() {
        Some('.' | ')' | ':') if digits > 0 && digits <= 2 => text[digits + 1..].trim(),
        _ => text,
    };
    ends_whole(&crate::flow::with_formula_subscripts(&crate::flow::whole_at_the_limit(text)))
}

/// A phrase cut by the form's length ends on a whole thought, never on a word
/// that only leads into the next: "Declaración de los Derechos del Hombre y",
/// "sometimes at the" (robot, 2026-11-06).
pub(crate) fn ends_whole(text: &str) -> String {
    const LEADS: &[&str] = &[
        "a", "an", "the", "of", "to", "and", "or", "by", "for", "with", "in", "on", "at", "into", "from", "its", "their", "as", "de", "del", "la", "el", "los", "las", "un", "una", "y", "o", "e",
        "u", "en", "con", "por", "para", "al", "su", "sus", "que", "como", "lo", "et", "le", "les", "des", "und", "der", "die", "das", "do", "da", "dos", "das", "di", "il",
    ];
    let mut words: Vec<&str> = text.trim().trim_end_matches(['.', ',', ';', ':', ' ', '(', '-', '–']).split(' ').collect();
    while words.len() > 1 && words.last().is_some_and(|w| LEADS.contains(&w.to_lowercase().as_str())) {
        words.pop();
    }
    words.join(" ").trim_end_matches([',', ';', ':', ' ', '(', '-', '–']).to_string()
}

fn same(a: &str, b: &str) -> bool {
    crate::routing::normalize(a) == crate::routing::normalize(b)
}

/// The card the screen draws, from the form: ideas cleaned, repeats dropped,
/// a point that only says its idea again dropped. None under three ideas: a
/// map of two is better as text than as a drawing.
pub fn card_from_form(form: &Value) -> Option<Value> {
    let centre = clean(form.get("centre").and_then(Value::as_str)?);
    let title = form.get("title").and_then(Value::as_str).map(clean).filter(|t| t.chars().count() >= 2);
    // A centre of numbers ("0,0", "8566,2.3522") is a position, not an idea (m93 Qwen, 10 Dec).
    let centre = if centre.chars().any(char::is_alphabetic) { centre } else { title.clone().unwrap_or_default() };
    // The word for the middle, not an idea: "center" sat in the middle of a map on covalent structures (m73, 6 Dec).
    let placeholder = ["center", "centre", "centro", "centre topic", "central idea", "main idea", "main topic", "topic", "tema", "idea central", "tema central"]
        .contains(&crate::routing::normalize(&centre).trim());
    // A sentence in the middle: "The diagrams above illustrate the electron transfer" (enemy set E07, m81 Cube 4B).
    let words = |s: &str| s.split_whitespace().count();
    let placeholder = placeholder || (words(&centre) > 6 && title.as_deref().is_some_and(|t| words(t) < words(&centre)));
    let centre = match (&title, placeholder) {
        (Some(title), true) => title.clone(),
        _ => centre,
    };
    if centre.chars().count() < 2 {
        return None;
    }
    let title = title.unwrap_or_else(|| centre.clone());
    let mut branches: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = vec![centre.clone()];
    let (mut junk, mut written_points) = (0usize, 0usize);
    for branch in form.get("branches")?.as_array()? {
        let Some(label) = branch.get("label").and_then(Value::as_str).map(clean) else { continue };
        if label.chars().count() < 2 || seen.iter().any(|s| same(s, &label)) {
            continue;
        }
        let mut points: Vec<String> = Vec::new();
        // Three points in one, joined by corner brackets: "Long lag phase」「Low antibody levels」「Takes time"
        // (Cube 4B, enemy set, m73, 6 Dec): each is a point of its own.
        let written: Vec<String> = branch
            .get("points")
            .and_then(Value::as_array)
            .map(|p| p.as_slice())
            .unwrap_or(&[])
            .iter()
            .filter_map(Value::as_str)
            .flat_map(|p| p.split(['」', '「']).map(str::to_string).collect::<Vec<_>>())
            .collect();
        written_points += written.len();
        for point in &written {
            if junk_point(point) {
                junk += 1;
                continue;
            }
            let point = whole_point(&without_echoes(&clean(point)));
            if point.chars().count() < 3 || same(&point, &label) || same(&point, &centre) || points.iter().any(|p| same(p, &point)) {
                continue;
            }
            points.push(point);
        }
        seen.push(label.clone());
        branches.push(json!({ "label": label, "points": points }));
        if branches.len() == 6 {
            break;
        }
    }
    // Most points were coordinates or places on the page: the form was not understood, and no map beats a map of
    // "10,0" and "top, left" (m93 Qwen: skeleton, water cycle, plant cell, 9-10 Dec).
    if written_points > 0 && junk * 2 >= written_points {
        return None;
    }
    (branches.len() >= 3).then(|| json!({ "type": "map", "title": title, "centre": centre, "branches": branches }))
}

/// A point that is a coordinate ("10,0", "100,50"), a number, or a place on the page ("top", "left", "oben").
fn junk_point(point: &str) -> bool {
    let plain = crate::routing::normalize(point);
    if !point.chars().any(char::is_alphabetic) {
        return true;
    }
    const PLACES: &[&str] = &[
        "top", "bottom", "left", "right", "center", "centre", "middle", "up", "down", "arriba", "abajo", "izquierda", "derecha",
        "centro", "dalt", "baix", "esquerra", "dreta", "oben", "unten", "links", "rechts", "mitte", "innen", "aussen", "haut", "bas",
        "gauche", "droite", "top left", "top right", "bottom left", "bottom right", "center left", "center right",
    ];
    PLACES.contains(&plain.trim())
}

/// "Occipital (Occipital) (Occipital) (Occip)", "Húmero (Humerus) (Humerus) (Humerus)": the name once (m93 Qwen, 10 Dec).
/// Two brackets or more after a name, all saying the same thing, or the same as the name.
fn without_echoes(point: &str) -> String {
    let Some(at) = point.find(" (") else { return point.to_string() };
    let head = point[..at].trim();
    let inside: Vec<String> = point[at..].split('(').map(|p| crate::routing::normalize(p.trim().trim_end_matches(')'))).filter(|p| !p.trim().is_empty()).collect();
    let first = inside.first().cloned().unwrap_or_default();
    let echo = inside.len() >= 2 && inside.iter().all(|p| first.starts_with(p.as_str()) || p.starts_with(first.as_str()) || crate::routing::normalize(head).starts_with(p.as_str()));
    if echo { head.to_string() } else { point.to_string() }
}

/// One line of an answer's outline: how deep it sits and what it says.
struct Line {
    depth: usize,
    text: String,
}

/// A line's words without Markdown: "**Fossil fuels**: burning coal" is
/// "Fossil fuels", the bold part being the idea's name; all capitals are
/// written as a sentence.
fn outline_words(text: &str) -> String {
    let text = text.trim();
    let named = text
        .strip_prefix("**")
        .and_then(|rest| rest.split_once("**"))
        .map(|(bold, _)| bold)
        .unwrap_or(text);
    let plain: String = named.chars().filter(|c| !matches!(c, '*' | '_' | '`' | '#')).collect();
    let plain = plain.trim().trim_end_matches(':').trim().to_string();
    if plain.chars().any(char::is_lowercase) || !plain.chars().any(char::is_uppercase) {
        return plain;
    }
    let lower = crate::text_safe::lower(&plain);
    let mut chars = lower.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// The outline an answer is written as: headings, list items (by their
/// indent) and tree lines ("├── Núcleo"), each with its depth.
fn outline_of(answer: &str) -> (Option<String>, Vec<Line>) {
    let mut centre = None;
    let mut lines = Vec::new();
    for raw in answer.lines() {
        if raw.contains("cube_artifact") {
            break;
        }
        let trimmed = raw.trim_end();
        let body = trimmed.trim_start();
        if body.is_empty() {
            continue;
        }
        let indent = trimmed.chars().take_while(|c| c.is_whitespace()).count();
        let hashes = body.chars().take_while(|c| *c == '#').count();
        if hashes > 0 && body[hashes..].starts_with(' ') {
            lines.push(Line { depth: hashes, text: outline_words(&body[hashes..]) });
            continue;
        }
        // A tree: each level is drawn four characters wider.
        let tree = trimmed.trim_start_matches(['│', '├', '└', '─', '|', '`', ' ', '\u{a0}']);
        if body.starts_with(['│', '├', '└']) {
            let drawn = trimmed.chars().count() - tree.chars().count();
            lines.push(Line { depth: 20 + drawn / 4, text: outline_words(tree) });
            continue;
        }
        let item = ["- ", "* ", "• ", "+ "].iter().find_map(|mark| body.strip_prefix(mark)).or_else(|| {
            let digits = body.chars().take_while(char::is_ascii_digit).count();
            (digits > 0 && digits <= 2 && (body[digits..].starts_with(". ") || body[digits..].starts_with(") "))).then(|| &body[digits + 2..])
        });
        if let Some(item) = item {
            lines.push(Line { depth: 10 + indent / 2, text: outline_words(item) });
            continue;
        }
        // A line all in bold before any list names what the map is about.
        let bold = body.starts_with("**") && body.trim_end_matches(':').ends_with("**");
        if bold && lines.is_empty() && centre.is_none() {
            // "**CENTRAL NODE: CLIMATE CHANGE**" is about climate change.
            let named = body.rsplit_once(':').map(|(_, after)| outline_words(after)).filter(|w| w.chars().count() >= 2);
            centre = Some(named.unwrap_or_else(|| outline_words(body)));
        } else if bold {
            lines.push(Line { depth: 9, text: outline_words(body) });
        }
    }
    (centre, lines)
}

/// A map from the outline the engine already wrote in its answer, for when
/// its form gave nothing that reads: Qwen wrote causes and effects with all
/// their points as a list, then a form that drew nothing (robot, 2026-11-08).
/// The ideas are the shallowest level with three or more; under two groups
/// ("causes", "effects") the level below them, taken from each group in turn
/// so both are on the map. Read by `card_from_form`, so the same cleaning and
/// the same three-idea floor apply.
pub fn card_from_outline(answer: &str) -> Option<Value> {
    let (centre, mut lines) = outline_of(answer);
    // A single top heading is the subject, not an idea.
    let top = lines.iter().map(|l| l.depth).min()?;
    let centre = match centre {
        Some(centre) => centre,
        None if lines.iter().filter(|l| l.depth == top).count() == 1 => lines.remove(lines.iter().position(|l| l.depth == top)?).text,
        None => return None,
    };
    let mut depths: Vec<usize> = lines.iter().map(|l| l.depth).collect();
    depths.sort_unstable();
    depths.dedup();
    let level = *depths.first()?;
    let groups: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| l.depth == level).map(|(i, _)| i).collect();
    let below = |at: usize| -> Vec<usize> {
        let depth = lines[at].depth;
        let next = lines[at + 1..].iter().position(|l| l.depth <= depth).map_or(lines.len(), |n| at + 1 + n);
        let child = lines[at + 1..next].iter().map(|l| l.depth).min();
        (at + 1..next).filter(|&i| Some(lines[i].depth) == child).collect()
    };
    let ideas: Vec<usize> = if groups.len() >= 3 {
        groups
    } else {
        let lists: Vec<Vec<usize>> = groups.iter().map(|&g| below(g)).collect();
        let mut taken = Vec::new();
        for round in 0..6 {
            for list in &lists {
                if let Some(&i) = list.get(round) {
                    taken.push(i);
                }
            }
        }
        taken.truncate(6);
        taken.sort_unstable();
        taken
    };
    let branches: Vec<Value> = ideas
        .iter()
        .map(|&i| json!({ "label": lines[i].text, "points": below(i).iter().take(2).map(|&p| lines[p].text.clone()).collect::<Vec<_>>() }))
        .collect();
    card_from_form(&json!({ "title": centre, "centre": centre, "branches": branches }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_point_cut_at_its_length_ends_whole() {
        assert_eq!(super::whole_point("Transfer of electrons between a metal and a non-metal. The atoms'"), "Transfer of electrons between a metal and a non-metal");
        assert_eq!(super::whole_point("Bill is assigned to a relevant committee that reviews it and ame"), "Bill is assigned to a relevant committee that reviews it and");
        assert_eq!(super::whole_point("Falls on hills"), "Falls on hills");
    }

    use super::*;

    #[test]
    fn a_map_is_read_from_the_answers_own_outline() {
        // Two groups, nested bold lists: both groups on the map.
        let lists = "Here is the outline.\n\n**MAIN TOPIC: RIVERS**\n\n*   **Where water comes from**\n    *   **Rain**\n        *   Falls on hills\n        *   Soaks into soil\n    *   **Snow melt**\n        *   Spring floods\n    *   **Springs**\n*   **What rivers do**\n    *   **Erosion**\n        *   Cuts valleys\n    *   **Deposition**\n        *   Builds deltas\n\nWant more?";
        let card = card_from_outline(lists).unwrap();
        assert_eq!(card["centre"], json!("Rivers"));
        let labels: Vec<&str> = card["branches"].as_array().unwrap().iter().map(|b| b["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Rain", "Snow melt", "Springs", "Erosion", "Deposition"]);
        assert_eq!(card["branches"][0]["points"], json!(["Falls on hills", "Soaks into soil"]));
        // A drawn tree.
        let tree = "**Sistema solar**\n├── **Planetas interiores** (rocosos)\n│   ├── Mercurio\n│   └── Venus\n├── **Planetas exteriores**\n│   └── Júpiter\n└── **Cinturón de asteroides**\n    └── Ceres";
        let card = card_from_outline(tree).unwrap();
        assert_eq!(card["centre"], json!("Sistema solar"));
        assert_eq!(card["branches"].as_array().unwrap().len(), 3);
        assert_eq!(card["branches"][0]["points"], json!(["Mercurio", "Venus"]));
        // Headings under one title.
        let headings = "# Volcanoes\n## Types\n- Shield\n## Parts\n- Crater\n## Dangers\n- Lava";
        assert_eq!(card_from_outline(headings).unwrap()["branches"].as_array().unwrap().len(), 3);
        // Prose, or a list of two, is no map.
        assert!(card_from_outline("Climate change is caused by greenhouse gases. It warms the planet.").is_none());
        assert!(card_from_outline("**Topic**\n- One\n- Two").is_none());
    }


    #[test]
    fn a_map_is_cleaned_and_needs_three_ideas() {
        let form = json!({
            "title": "Radical functions",
            "centre": "Radical functions",
            "branches": [
                {"label": "1. Domain", "points": ["Radicand must be ≥ 0", "Radicand must be ≥ 0", "Domain"]},
                {"label": "Range", "points": ["Starts at the vertex value"]},
                {"label": "domain", "points": []},
                {"label": "Graph shape", "points": ["Half a parabola on its side", "CO2 example"]},
                {"label": "Radical functions", "points": []}
            ]
        });
        let card = card_from_form(&form).unwrap();
        let labels: Vec<&str> = card["branches"].as_array().unwrap().iter().map(|b| b["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Domain", "Range", "Graph shape"]);
        assert_eq!(card["branches"][0]["points"], json!(["Radicand must be ≥ 0"]));
        assert_eq!(card["branches"][2]["points"][1], json!("CO₂ example"));
        let years = json!({"title": "Sales", "centre": "Sales", "branches": [{"label": "2019", "points": []}, {"label": "2020", "points": []}, {"label": "2021", "points": []}]});
        assert_eq!(card_from_form(&years).unwrap()["branches"][0]["label"], json!("2019"));
        let two = json!({"title": "T", "centre": "Topic", "branches": [{"label": "One", "points": []}, {"label": "Two", "points": []}]});
        assert!(card_from_form(&two).is_none());
    }
}

#[cfg(test)]
mod p_m173_tests {
    use serde_json::json;

    #[test]
    fn a_map_of_coordinates_or_places_is_no_map() {
        let coords = json!({"title": "Esqueleto Humano", "centre": "0,0", "branches": [
            {"label": "Cráneo", "points": ["10,0"]}, {"label": "Cara", "points": ["10,0", "20,0"]}, {"label": "Torax", "points": ["30,0", "40,0"]}, {"label": "Brazo", "points": ["50,0", "60,0"]}]});
        assert!(super::card_from_form(&coords).is_none());
        let places = json!({"title": "Animal Cell", "centre": "Animal Cell", "branches": [
            {"label": "Membrana", "points": ["top", "bottom"]}, {"label": "Citoplasma", "points": ["left", "right"]}, {"label": "Nucli", "points": ["top", "bottom"]}]});
        assert!(super::card_from_form(&places).is_none());
        // A real map stays, its echoes gone.
        let real = json!({"title": "Esquelet", "centre": "Esquelet", "branches": [
            {"label": "Crani", "points": ["Frontal", "Occipital (Occipital) (Occipital) (Occipital) (Occip)"]},
            {"label": "Columna", "points": ["Cervicals: 7 vertebres", "Lumbars"]},
            {"label": "Braç", "points": ["Húmer (Humerus) (Humerus) (Humerus)", "Radi"]}]});
        let card = super::card_from_form(&real).expect("map");
        let text = card.to_string();
        assert!(text.contains("\"Occipital\"") && text.contains("\"Húmer\""), "{text}");
        assert!(text.contains("Cervicals: 7 vertebres"), "{text}");
        assert_eq!(super::without_echoes("Iris (part of the eye)"), "Iris (part of the eye)");
    }
}
