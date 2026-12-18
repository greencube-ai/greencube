//! Timelines drawn by code: the engine fills a short form after its answer
//! (each event's date, name and a few words) and the screen lays them out in
//! order. "hazme una línea del tiempo de la Segunda Guerra Mundial" had no
//! drawing to go to (2026-11-06). Like flowcharts and concept maps: the engine
//! names what, code checks it and draws it.

use serde_json::{json, Value};

/// A timeline asked for by name, in the languages people write to GreenCube in.
pub fn asked(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let spaced = format!(" {} ", plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    [
        " timeline ", " timelines ", " time line ", " linea del tiempo ", " linea de tiempo ", " lineas del tiempo ", " eje cronologico ", " eje del tiempo ", " cronologia ", " frise chronologique ",
        " linia del temps ", " linia de temps ", " linies del temps ", " eix cronologic ", " zeitstrahl ", " zeitleiste ", " linha do tempo ", " linea del tempo ", " chronological ", " cronologica ",
    ]
    .iter()
    .any(|p| spaced.contains(p))
}

/// The form: a title and three to ten events, each a date, a name and a few
/// words, in order. No example in it, so nothing to copy.
pub const FORM_GRAMMAR: &str = r#"root ::= "{\"type\":\"timeline\",\"title\":" text ",\"items\":[" item "," item "," item ("," item){0,7} "]}" "</greencube_artifact>"
item ::= "{\"date\":" date ",\"label\":" label ",\"detail\":" detail "}"
text ::= "\"" letter [^"\\\n{}\[\]<]{1,50} "\""
date ::= "\"" [0-9a-zA-Z\u00C0-\u024F] [^"\\\n{}\[\]<]{0,24} "\""
label ::= "\"" letter [^"\\\n{}\[\]<]{1,64} "\""
detail ::= "\"" letter [^"\\\n{}\[\]<]{2,90} "\""
letter ::= [a-zA-Z0-9\u00BF\u00A1\u00C0-\u024F\u0370-\u1FFF\u3040-\uFFDC]
"#;

/// Room for the form, in tokens: ten events in Spanish.
pub const FORM_ROOM: u32 = 520;

/// The card the screen draws: events cleaned, repeats dropped. None under
/// three events: a list that short is better as text.
pub fn card_from_form(form: &Value) -> Option<Value> {
    let title = form.get("title").and_then(Value::as_str).map(str::trim).filter(|t| t.chars().count() >= 2)?.to_string();
    let mut items: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for item in form.get("items")?.as_array()? {
        let text = |key: &str| item.get(key).and_then(Value::as_str).map(|s| crate::concept_map::ends_whole(&crate::flow::whole_at_the_limit(s.trim()))).unwrap_or_default();
        let (date, label, detail) = (text("date"), text("label"), text("detail"));
        let key = crate::routing::normalize(&format!("{date} {label}"));
        if label.chars().count() < 2 || detail.chars().count() < 3 || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let mut entry = json!({ "label": label, "detail": detail });
        if !date.is_empty() {
            entry["date"] = json!(date);
        }
        items.push(entry);
    }
    // In the order of time, whatever order the engine wrote them in: "476, 451,
    // 493" came back for the Middle Ages (robot, Qwen, 2026-11-07). Only when every
    // date has a year; a stable sort keeps same-year events as written.
    let years: Vec<Option<i64>> = items.iter().map(|i| i.get("date").and_then(Value::as_str).and_then(year_of)).collect();
    if years.iter().all(Option::is_some) {
        let mut paired: Vec<(i64, Value)> = years.into_iter().flatten().zip(items).collect();
        paired.sort_by_key(|(year, _)| *year);
        items = paired.into_iter().map(|(_, item)| item).collect();
    }
    (items.len() >= 3).then(|| json!({ "type": "timeline", "title": title, "items": items }))
}

/// The year a date names: its first number, below zero before Christ
/// ("44 a.C.", "500 BC"). None when it names no number ("siglo V").
fn year_of(date: &str) -> Option<i64> {
    let compact: String = date.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let start = compact.find(|c: char| c.is_ascii_digit())?;
    let digits: String = compact[start..].chars().take_while(char::is_ascii_digit).collect();
    let year: i64 = digits.parse().ok()?;
    let after = &compact[start + digits.len()..];
    let before_christ = ["ac", "bc", "antesde"].iter().any(|w| after.starts_with(w));
    Some(if before_christ { -year } else { year })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timeline_is_asked_and_cleaned() {
        assert!(asked("hazme una línea del tiempo de la edad media"));
        assert!(asked("fes una línia del temps de la revolució industrial"));
        assert!(asked("timeline of the cold war pls"));
        assert!(!asked("what time is it"));
        let form = json!({"title": "WW2", "items": [
            {"date": "1939", "label": "Invasion of Poland", "detail": "Germany invades Poland."},
            {"date": "1939", "label": "Invasion of Poland", "detail": "Again."},
            {"date": "1941", "label": "Pearl Harbor", "detail": "The US enters the war"},
            {"date": "1945", "label": "End of the war", "detail": "Germany and Japan surrender"}
        ]});
        let card = card_from_form(&form).unwrap();
        assert_eq!(card["items"].as_array().unwrap().len(), 3);
        assert_eq!(card["items"][0]["detail"], json!("Germany invades Poland"));
        // Put in the order of time; left as written when a date has no year.
        let form = json!({"title": "Edad Media", "items": [
            {"date": "476 d.C", "label": "Caída de Roma", "detail": "Fin del Imperio de Occidente"},
            {"date": "451 d.C", "label": "Campos Catalaunenses", "detail": "Atila es detenido"},
            {"date": "44 a.C.", "label": "Muerte de César", "detail": "Asesinado en el Senado"},
            {"date": "1492", "label": "Fin", "detail": "Llegada a América"}
        ]});
        let card = card_from_form(&form).unwrap();
        let labels: Vec<&str> = card["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Muerte de César", "Campos Catalaunenses", "Caída de Roma", "Fin"]);
        let form = json!({"title": "Roma", "items": [
            {"date": "siglo V", "label": "Caída", "detail": "Fin de Occidente"},
            {"date": "27 a.C.", "label": "Imperio", "detail": "Augusto emperador"},
            {"date": "1453", "label": "Bizancio", "detail": "Cae Constantinopla"}
        ]});
        assert_eq!(card_from_form(&form).unwrap()["items"][0]["label"], json!("Caída"));
    }
}
