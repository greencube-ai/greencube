//! Simple circuits drawn by code: the engine says series or parallel and
//! picks the parts from a closed list; the screen draws the standard symbols
//! and wires, labelled from the app's own words in the person's language.
//! Every engine answered "hazme un diagrama de un circuito en serie con una
//! pila y dos bombillas" with a page with no drawing or code to run (robot,
//! 2026-10-28).

use serde_json::{json, Value};

/// The parts a school circuit is made of, as the form names them.
pub const PARTS: &[&str] = &["battery", "bulb", "resistor", "switch", "motor", "buzzer", "led"];

/// The grammar for the form: a title, series or parallel, and one to six
/// parts besides the battery, each from `PARTS`.
pub const FORM_GRAMMAR: &str = r#"root ::= "{\"type\":\"circuit\",\"title\":" text ",\"layout\":" ("\"series\"" | "\"parallel\"") ",\"parts\":[" part ("," part){0,5} "]}" "</greencube_artifact>"
text ::= "\"" [^"\\\n{}\[\]<]{2,60} "\""
part ::= "\"battery\"" | "\"bulb\"" | "\"resistor\"" | "\"switch\"" | "\"motor\"" | "\"buzzer\"" | "\"led\""
"#;

/// The card the screen draws: one battery (the source, drawn once however
/// many the form names) and the other parts in order. None with no part to
/// power: a battery alone is no circuit.
pub fn card_from_form(form: &Value, message: &str, spanish: bool) -> Option<Value> {
    let title = form.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    // What the person named wins over the form: "tres bombillas y un
    // interruptor" came back from E2B as three resistors and two bulbs
    // (2026-10-29).
    let plain = crate::routing::normalize(message);
    let layout = if plain.contains("paralel") || plain.contains("parallel") {
        "parallel"
    } else if plain.contains("serie") {
        "series"
    } else {
        match form.get("layout").and_then(Value::as_str) {
            Some("parallel") => "parallel",
            _ => "series",
        }
    };
    let named = parts_named(message);
    let parts: Vec<&str> = if named.is_empty() {
        form.get("parts")?
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .filter(|p| PARTS.contains(p) && *p != "battery")
            .take(6)
            .collect()
    } else {
        named
    };
    if parts.is_empty() {
        return None;
    }
    let name = |part: &str| -> &'static str {
        match (part, spanish) {
            ("battery", false) => "Battery",
            ("battery", true) => "Pila",
            ("bulb", false) => "Bulb",
            ("bulb", true) => "Bombilla",
            ("resistor", false) => "Resistor",
            ("resistor", true) => "Resistencia",
            ("switch", false) => "Switch",
            ("switch", true) => "Interruptor",
            ("motor", _) => "Motor",
            ("buzzer", false) => "Buzzer",
            ("buzzer", true) => "Zumbador",
            (_, _) => "LED",
        }
    };
    // Numbered when a part comes more than once: "Bulb 1", "Bulb 2".
    let labels: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let same = parts.iter().filter(|p| *p == part).count();
            if same > 1 {
                let nth = parts[..=i].iter().filter(|p| *p == part).count();
                format!("{} {nth}", name(part))
            } else {
                name(part).to_string()
            }
        })
        .collect();
    let fallback = match (layout, spanish) {
        ("series", false) => "Series circuit",
        ("series", true) => "Circuito en serie",
        (_, false) => "Parallel circuit",
        (_, true) => "Circuito en paralelo",
    };
    Some(json!({
        "type": "circuit",
        "title": if title.is_empty() { fallback.to_string() } else { title },
        "layout": layout,
        "source": name("battery"),
        "parts": parts.iter().zip(&labels).map(|(part, label)| json!({ "kind": part, "label": label })).collect::<Vec<_>>(),
    }))
}

/// The parts a message names, with their counts, in the order named:
/// "tres bombillas y un interruptor" -> bulb, bulb, bulb, switch. A part
/// named with no number counts once. The battery is the source, drawn
/// anyway, so it is not listed.
fn parts_named(message: &str) -> Vec<&'static str> {
    const WORDS: &[(&str, &str)] = &[
        ("bulb", "bulb"), ("bulbs", "bulb"), ("lamp", "bulb"), ("lamps", "bulb"), ("bombilla", "bulb"), ("bombillas", "bulb"),
        ("lampara", "bulb"), ("lamparas", "bulb"), ("bombeta", "bulb"),
        ("resistor", "resistor"), ("resistors", "resistor"), ("resistance", "resistor"), ("resistencia", "resistor"), ("resistencias", "resistor"),
        ("switch", "switch"), ("switches", "switch"), ("interruptor", "switch"), ("interruptores", "switch"),
        ("motor", "motor"), ("motors", "motor"), ("motores", "motor"),
        ("buzzer", "buzzer"), ("buzzers", "buzzer"), ("zumbador", "buzzer"), ("zumbadores", "buzzer"), ("timbre", "buzzer"),
        ("led", "led"), ("leds", "led"), ("diodo", "led"),
    ];
    const NUMBERS: &[(&str, usize)] = &[
        ("a", 1), ("an", 1), ("one", 1), ("two", 2), ("three", 3), ("four", 4), ("five", 5), ("six", 6),
        ("un", 1), ("una", 1), ("uno", 1), ("dos", 2), ("tres", 3), ("cuatro", 4), ("cinco", 5), ("seis", 6),
    ];
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut out = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let Some((_, part)) = WORDS.iter().find(|(w, _)| w == word) else { continue };
        let count = i
            .checked_sub(1)
            .and_then(|j| words[j].parse::<usize>().ok().or_else(|| NUMBERS.iter().find(|(w, _)| *w == words[j]).map(|(_, n)| *n)))
            .unwrap_or(1)
            .clamp(1, 6);
        for _ in 0..count {
            if out.len() < 6 {
                out.push(*part);
            }
        }
    }
    out
}

/// A message that asks for a circuit drawn: "hazme un diagrama de un
/// circuito en serie", "draw a parallel circuit with two bulbs". A question
/// about circuits alone stays text ("what is a series circuit?").
pub fn asks_for_a_circuit(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    const MADE: &[&str] = &["web", "webpage", "website", "html", "app", "pagina", "codigo", "code", "python", "arduino", "javascript"];
    if has(MADE) {
        return false;
    }
    // A racing circuit is not drawn with a battery.
    if has(&["formula", "f1", "race", "racing", "carrera", "carreras", "monza", "track", "moto", "motogp"]) {
        return false;
    }
    const CIRCUIT: &[&str] = &["circuit", "circuits", "circuito", "circuitos", "wiring", "cableado"];
    const DRAW: &[&str] = &[
        "diagram", "diagrams", "diagrama", "diagramas", "draw", "dibuja", "dibujame", "dibujalo", "dibujala", "dibujalos", "dibujalas", "dibujamelo", "dibujamela", "esquema", "schematic", "sketch",
        "make", "haz", "hazme", "haces", "hacer", "dibujar", "dibujo", "show", "muestrame", "build", "monta", "look", "looks", "picture", "pinta", "pintame",
    ];
    has(CIRCUIT) && (has(DRAW) || words.iter().any(|w| crate::routing::draw_word(w)))
}

/// A circuit beside a lesson about one, unasked: Ohm's law over a battery and a
/// resistor, a series or a parallel circuit with two bulbs ("explícame la ley de
/// ohm, tengo examen" drew nothing, robot 2026-11-05). Learning questions only.
pub fn circuit_to_show(message: &str, spanish: bool) -> Option<Value> {
    if !crate::templates::learning_question(message) {
        return None;
    }
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    if has(&["web", "webpage", "website", "html", "app", "codigo", "code", "python", "arduino", "formula", "f1", "race", "racing", "carrera", "carreras", "track", "moto"]) {
        return None;
    }
    let ohm = has(&["ohm", "ohms", "ohmios"]) && has(&["law", "ley"]);
    let circuit = has(&["circuit", "circuits", "circuito", "circuitos"]);
    let series = has(&["series", "serie"]);
    let parallel = has(&["parallel", "paralelo", "paralela", "paralelos"]);
    let (title, layout, parts) = if ohm {
        (if spanish { "Ley de Ohm: V = I · R" } else { "Ohm's law: V = I × R" }, "series", vec!["resistor"])
    } else if circuit && series != parallel {
        ("", if series { "series" } else { "parallel" }, vec!["bulb", "bulb"])
    } else {
        return None;
    };
    // The parts named win ("a series circuit with three bulbs"), as in a drawing asked for.
    let asked = if ohm { "" } else { message };
    let mut card = card_from_form(&json!({ "title": title, "layout": layout, "parts": parts }), asked, spanish)?;
    // Ohm's law: which part is V and which is R.
    if ohm {
        card["source"] = json!(if spanish { "Pila (V)" } else { "Battery (V)" });
        card["parts"][0]["label"] = json!(if spanish { "Resistencia (R)" } else { "Resistor (R)" });
    }
    Some(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lesson_on_a_circuit_gets_its_drawing() {
        let card = circuit_to_show("explicame la ley de ohm con un ejemplo, tengo examen de fisica", true).unwrap();
        assert_eq!(card["title"], "Ley de Ohm: V = I · R");
        assert_eq!(card["parts"][0]["kind"], "resistor");
        assert_eq!((card["source"].as_str(), card["parts"][0]["label"].as_str()), (Some("Pila (V)"), Some("Resistencia (R)")));
        let card = circuit_to_show("what is a parallel circuit? I have a physics test", false).unwrap();
        assert_eq!((card["layout"].as_str(), card["parts"].as_array().unwrap().len()), (Some("parallel"), 2));
        let card = circuit_to_show("explain a series circuit with three bulbs for my science class", false).unwrap();
        assert_eq!(card["parts"].as_array().unwrap().len(), 3);
        for not in [
            "what is the difference between series and parallel circuits for my physics exam",
            "explain the F1 circuit of Monza",
            "my ohm meter is broken",
            "write python code for ohm's law for my class",
        ] {
            assert!(circuit_to_show(not, false).is_none(), "{not}");
        }
    }

    #[test]
    fn a_circuit_card_names_its_parts_in_the_persons_language() {
        let form = json!({"title":"","layout":"series","parts":["battery","bulb","bulb","switch"]});
        let card = card_from_form(&form, "hazme un circuito", true).unwrap();
        assert_eq!(card["title"], "Circuito en serie");
        assert_eq!(card["source"], "Pila");
        let labels: Vec<&str> = card["parts"].as_array().unwrap().iter().map(|p| p["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Bombilla 1", "Bombilla 2", "Interruptor"]);
        let english = card_from_form(&json!({"title":"Two bulbs","layout":"parallel","parts":["bulb","resistor"]}), "draw a circuit", false).unwrap();
        assert_eq!(english["layout"], "parallel");
        assert_eq!(english["parts"][1]["label"], "Resistor");
        assert!(card_from_form(&json!({"title":"x","layout":"series","parts":["battery"]}), "draw a circuit", false).is_none());
        // What the person named wins over a wrong form.
        let named = card_from_form(
            &json!({"title":"","layout":"series","parts":["resistor","resistor","resistor","bulb","bulb"]}),
            "dibuja un circuito en paralelo con tres bombillas y un interruptor",
            true,
        )
        .unwrap();
        assert_eq!(named["layout"], "parallel");
        let kinds: Vec<&str> = named["parts"].as_array().unwrap().iter().map(|p| p["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["bulb", "bulb", "bulb", "switch"]);
        assert_eq!(parts_named("a series circuit with 2 bulbs, a switch and a motor"), ["bulb", "bulb", "switch", "motor"]);
        let english = card_from_form(&json!({"title":"","layout":"series","parts":["bulb"]}), "draw a parallel circuit with two lamps", false).unwrap();
        assert_eq!(english["layout"], "parallel");
    }

    #[test]
    fn a_circuit_to_draw_is_told_from_a_question_about_one() {
        for asked in [
            "hazme un diagrama de un circuito en serie con una pila y dos bombillas",
            "draw a parallel circuit with two bulbs and a switch",
            "can you make a circuit diagram with a motor",
            "dibuja un circuito con una resistencia",
        ] {
            assert!(asks_for_a_circuit(asked), "{asked}");
        }
        for not in [
            "what is a series circuit?",
            "explica la diferencia entre circuito en serie y paralelo",
            "write arduino code for a circuit with a led",
            "draw me a diagram of the water cycle",
        ] {
            assert!(!asks_for_a_circuit(not), "{not}");
        }
    }
}
