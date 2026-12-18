//! Free-body diagrams drawn by code: the object, the surface it is on, and an
//! arrow for each force with its name. The engine fills a short form after its
//! answer (each force's name and its direction from a fixed list); code draws
//! the arrows where they point. "can u draw the forces" after a question about
//! a box pushed across a floor got a concept map (robot, 2026-11-06): forces
//! are arrows, and a physics teacher draws them as arrows.

use serde_json::{json, Value};

/// Forces asked to be drawn, or a free-body diagram by name.
pub fn asked(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let spaced = format!(" {} ", words.join(" "));
    [" free body ", " freebody ", " force diagram ", " forces diagram ", " cuerpo libre ", " diagrama de fuerzas ", " diagrama de cuerpo libre ", " dcl ", " kraftediagramm ", " diagramme des forces "]
        .iter()
        .any(|p| spaced.contains(p))
        || words.iter().any(|w| matches!(*w, "forces" | "force" | "fuerzas" | "fuerza" | "krafte" | "kraft" | "forcas" | "forze"))
}

/// The directions a force can point, as a physics book draws them.
pub const DIRECTIONS: &[&str] = &["up", "down", "left", "right", "up-left", "up-right", "down-left", "down-right", "normal", "up the slope", "down the slope"];

/// The form: a title, the object, its surface, and one to six forces.
pub const FORM_GRAMMAR: &str = r#"root ::= "{\"type\":\"forces\",\"title\":" text ",\"object\":" short ",\"surface\":" surface ",\"forces\":[" force ("," force){0,5} "]}" "</greencube_artifact>"
force ::= "{\"label\":" short ",\"direction\":" direction "}"
surface ::= "\"flat\"" | "\"ramp\"" | "\"hanging\"" | "\"none\""
direction ::= "\"up\"" | "\"down\"" | "\"left\"" | "\"right\"" | "\"up-left\"" | "\"up-right\"" | "\"down-left\"" | "\"down-right\"" | "\"normal\"" | "\"up the slope\"" | "\"down the slope\""
text ::= "\"" letter [^"\\\n{}\[\]<]{1,50} "\""
short ::= "\"" letter [^"\\\n{}\[\]<]{1,28} "\""
letter ::= [a-zA-Z0-9\u00BF\u00A1\u00C0-\u024F\u0370-\u1FFF\u3040-\uFFDC]
"#;

pub const FORM_ROOM: u32 = 260;

/// The card the screen draws: forces with a known direction, repeats
/// dropped. On a flat floor "normal" is up; off a ramp "up/down the slope"
/// make no sense and the force is left out rather than drawn wrong.
pub fn card_from_form(form: &Value) -> Option<Value> {
    let title = form.get("title").and_then(Value::as_str).map(str::trim).filter(|t| t.chars().count() >= 2)?.to_string();
    // The object's name, when it is one: E2B wrote "description" in it (robot, 2026-11-06).
    const NOT_A_NAME: &[&str] = &["description", "descripcion", "object", "objeto", "diagram", "diagrama", "item", "thing", "body", "cuerpo", "name", "nombre", "title", "titulo"];
    let object = form
        .get("object")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty() && t.chars().count() <= 14 && !NOT_A_NAME.contains(&crate::routing::normalize(t).as_str()))
        .unwrap_or("")
        .to_string();
    let surface = form.get("surface").and_then(Value::as_str).filter(|s| ["flat", "ramp", "hanging", "none"].contains(s)).unwrap_or("none");
    let mut forces: Vec<Value> = Vec::new();
    for force in form.get("forces")?.as_array()? {
        // "F_applied" and "F_{N}" as a reader writes them: "F applied", "F N".
        let label = force.get("label").and_then(Value::as_str).map(|l| l.replace("_{", " ").replace(['_', '{', '}'], " ").split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        let label = label.as_str();
        let Some(mut direction) = force.get("direction").and_then(Value::as_str).filter(|d| DIRECTIONS.contains(d)) else { continue };
        if label.chars().count() < 1 {
            continue;
        }
        if surface != "ramp" {
            match direction {
                "normal" => direction = "up",
                "up the slope" | "down the slope" => continue,
                _ => {}
            }
        }
        if forces.iter().any(|f| f["label"].as_str().is_some_and(|l| crate::routing::normalize(l) == crate::routing::normalize(label))) {
            continue;
        }
        forces.push(json!({ "label": label, "direction": direction }));
    }
    (!forces.is_empty()).then(|| json!({ "type": "forces", "title": title, "object": object, "surface": surface, "forces": forces }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forces_are_asked_and_kept_where_they_point() {
        assert!(asked("can u draw the forces"));
        assert!(asked("hazme el diagrama de cuerpo libre"));
        assert!(!asked("draw the water cycle"));
        let form = json!({"title": "Box pushed", "object": "Box", "surface": "flat", "forces": [
            {"label": "Weight", "direction": "down"},
            {"label": "Normal force", "direction": "normal"},
            {"label": "Push", "direction": "right"},
            {"label": "Friction", "direction": "left"},
            {"label": "Slope pull", "direction": "down the slope"},
            {"label": "weight", "direction": "down"}
        ]});
        let card = card_from_form(&form).unwrap();
        let dirs: Vec<&str> = card["forces"].as_array().unwrap().iter().map(|f| f["direction"].as_str().unwrap()).collect();
        assert_eq!(dirs, ["down", "up", "right", "left"]);
    }
}
