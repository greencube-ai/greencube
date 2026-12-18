//! The supply and demand diagram, drawn by code: two straight curves, their
//! meeting point, and the shifted curve when the question moves one. Economics
//! teaches with this picture and no numbers, so the axes carry names, not
//! ticks. "Why does a rise in demand push the price up?" got an answer in words
//! and an offer to "discuss the demand curve" (graders, 2026-11-05).

use serde_json::{json, Value};

const UP: &[&str] = &["rise", "rises", "rising", "increase", "increases", "increased", "grows", "higher", "up", "sube", "suben", "subida", "aumenta", "aumento", "aumentan", "crece", "mayor"];
const DOWN: &[&str] = &["fall", "falls", "falling", "drop", "drops", "decrease", "decreases", "decreased", "lower", "down", "baja", "bajan", "bajada", "disminuye", "disminucion", "cae", "caida", "menor"];
const DEMAND: &[&str] = &["demand", "demanda"];
const SUPPLY: &[&str] = &["supply", "oferta"];

/// Words that ask for a drawing of the curves themselves.
const DRAWN: &[&str] = &["draw", "graph", "diagram", "plot", "chart", "curve", "curves", "grafico", "grafica", "diagrama", "dibuja", "dibujame", "curva", "curvas", "grafic", "dibuixa"];

/// A price ceiling or floor on the supply and demand diagram: the curves, the line below (ceiling) or above (floor)
/// the meeting point, where it cuts each curve, and the shortage or surplus between. "draw the graph for the price
/// ceiling" got a mind map with coordinates as branches (enemy set E04, m78 Qwen, 7 Dec).
fn intervention_diagram(plain: &str, message: &str, spanish: bool) -> Option<Value> {
    let padded = format!(" {plain} ");
    let has = |list: &[&str]| list.iter().any(|w| padded.contains(w));
    let ceiling = has(&[" price ceiling", " ceiling price", " price cap", " rent cap", " precio maximo", " precios maximos", " techo de precio", " precio tope", " tope de precio", " preu maxim"]);
    let floor = has(&[" price floor", " floor price", " minimum price", " precio minimo", " precios minimos", " suelo de precio", " precio suelo", " preu minim"]);
    let words: Vec<&str> = plain.split_whitespace().collect();
    if ceiling == floor || !(words.iter().any(|w| DRAWN.contains(w)) || crate::templates::learning_question(message)) {
        return None;
    }
    let line = |from: f64, slope: f64| -> Vec<Value> { (0..=20u32).map(|k| f64::from(k) * 0.5).map(|q| json!([q, from + slope * q])).collect() };
    // Supply P = 1 + 0.8Q, demand P = 9 - 0.8Q, meeting at (5, 5); the line 2 below or above.
    let price: f64 = if ceiling { 3.0 } else { 7.0 };
    let (q_supplied, q_demanded) = ((price - 1.0) / 0.8, (9.0 - price) / 0.8);
    let (supply, demand, quantity, price_axis) =
        if spanish { ("Oferta (S)", "Demanda (D)", "Cantidad (Q)", "Precio (P)") } else { ("Supply (S)", "Demand (D)", "Quantity (Q)", "Price (P)") };
    let (line_label, gap, title) = match (ceiling, spanish) {
        (true, false) => ("Price ceiling", "Shortage", "Price ceiling below equilibrium: a shortage"),
        (true, true) => ("Precio máximo", "Escasez", "Precio máximo por debajo del equilibrio: escasez"),
        (false, false) => ("Price floor", "Surplus", "Price floor above equilibrium: a surplus"),
        (false, true) => ("Precio mínimo", "Excedente", "Precio mínimo por encima del equilibrio: excedente"),
    };
    Some(json!({
        "type": "graph",
        "title": title,
        "x": [0.0, 10.0],
        "y": [0.0, 10.0],
        "axes": [quantity, price_axis],
        "series": [
            { "label": supply, "points": line(1.0, 0.8) },
            { "label": demand, "points": line(9.0, -0.8) },
            { "label": line_label, "points": [[0.0, price], [10.0, price]] },
        ],
        "marks": [
            { "x": 5.0, "y": 5.0, "label": "E" },
            { "x": q_supplied, "y": price, "label": "Qs" },
            { "x": q_demanded, "y": price, "label": "Qd" },
            { "x": 5.0, "y": price + if ceiling { -0.6 } else { 0.6 }, "label": gap },
        ],
    }))
}

/// The diagram for a question about how supply and demand set a price.
pub fn diagram_to_show(message: &str, spanish: bool) -> Option<Value> {
    let plain = crate::routing::normalize(message);
    if let Some(card) = intervention_diagram(&plain, message, spanish) {
        return Some(card);
    }
    // Each word with the sentence or clause it is in: "when demand falls? price and
    // quantity" is a fall in demand, and then the price (robot, 2026-11-05).
    let pieces: Vec<String> = message.split(['.', '?', '!', ';', ',', '¿', '¡', ':']).map(crate::routing::normalize).collect();
    let (words, clause): (Vec<&str>, Vec<usize>) =
        pieces.iter().enumerate().flat_map(|(c, piece)| piece.split_whitespace().map(move |w| (w, c))).unzip();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    const PRICE: &[&str] = &["price", "prices", "precio", "precios"];
    let is_price = |i: usize| words.get(i).is_some_and(|w| PRICE.contains(w));
    // A change word said of the price ("a higher price", "sube el precio"): that is
    // a movement along the curves, not a curve moving.
    let of_price = |i: usize| (i.saturating_sub(2)..=i + 2).any(|j| j != i && clause.get(j) == Some(&clause[i]) && is_price(j));
    // Which curve moves, and which way: the change word nearest to "demand" or
    // "supply". "supply doesnt change" moves nothing.
    let mut shift: Option<(bool, i32)> = None;
    let mut shift_at = usize::MAX;
    let mut nearest = usize::MAX;
    for (i, word) in words.iter().enumerate() {
        let direction = if UP.contains(word) { 1 } else if DOWN.contains(word) { -1 } else { continue };
        if of_price(i) {
            continue;
        }
        for (j, other) in words.iter().enumerate() {
            let curve = if DEMAND.contains(other) { true } else if SUPPLY.contains(other) { false } else { continue };
            let distance = i.abs_diff(j);
            if distance <= 3 && distance < nearest {
                nearest = distance;
                shift = Some((curve, direction));
                shift_at = i;
            }
        }
    }
    // "Why does a higher price lower demand?": the price changed first, and the
    // quantity bought follows along the curve. Drawing the demand curve moving
    // would teach the classic mistake (review, 2026-11-05).
    let price_moved_at = words
        .iter()
        .enumerate()
        .filter(|(i, w)| (UP.contains(w) || DOWN.contains(w)) && of_price(*i))
        .map(|(i, _)| i)
        .min();
    if price_moved_at.is_some_and(|at| at < shift_at) {
        shift = None;
    }
    // "oferta" is also a sale and "supply" a power supply: alone, the word counts
    // only when it moves ("baja la oferta"); "demanda"/"demand" counts with a price.
    let price = has(PRICE);
    let supply_moves = shift.is_some_and(|(demand, _)| !demand);
    let both = has(DEMAND) && has(SUPPLY);
    if !(both || (price && (has(DEMAND) || supply_moves))) {
        return None;
    }
    let learning = crate::templates::learning_question(message)
        || has(&["why", "econ", "economics", "economy", "economia", "explain", "explica", "explicame"])
        || has(DRAWN)
        || plain.contains("por que")
        || plain.contains("porque");
    if !learning {
        return None;
    }
    let names = if spanish {
        ["Oferta (S)", "Demanda (D)", "Cantidad (Q)", "Precio (P)", "Oferta y demanda"]
    } else {
        ["Supply (S)", "Demand (D)", "Quantity (Q)", "Price (P)", "Supply and demand"]
    };
    let line = |from: f64, slope: f64| -> Vec<Value> { (0..=20u32).map(|k| f64::from(k) * 0.5).map(|q| json!([q, from + slope * q])).collect() };
    let mut series = vec![
        json!({ "label": names[0], "points": line(1.0, 0.8) }),
        json!({ "label": names[1], "points": line(9.0, -0.8) }),
    ];
    let mut marks = vec![json!({ "x": 5.0, "y": 5.0, "label": "E1" })];
    let mut title = names[4].to_string();
    if let Some((demand, direction)) = shift {
        // The moved curve sits 2 units of quantity to the right (more) or left (less).
        let moved = 2.0 * f64::from(direction);
        let (label, from, slope) = if demand {
            (if spanish { "Demanda nueva (D2)" } else { "New demand (D2)" }, 9.0 + 0.8 * moved, -0.8)
        } else {
            (if spanish { "Oferta nueva (S2)" } else { "New supply (S2)" }, 1.0 - 0.8 * moved, 0.8)
        };
        series.push(json!({ "label": label, "points": line(from, slope) }));
        // Where the moved curve meets the one that stayed.
        let q = if demand { (from - 1.0) / 1.6 } else { (9.0 - from) / 1.6 };
        let p = if demand { 1.0 + 0.8 * q } else { 9.0 - 0.8 * q };
        marks.push(json!({ "x": q, "y": p, "label": "E2" }));
        let what = match (demand, direction > 0, spanish) {
            (true, true, false) => "demand rises",
            (true, false, false) => "demand falls",
            (false, true, false) => "supply rises",
            (false, false, false) => "supply falls",
            (true, true, true) => "sube la demanda",
            (true, false, true) => "baja la demanda",
            (false, true, true) => "sube la oferta",
            (false, false, true) => "baja la oferta",
        };
        title = format!("{title}: {what}");
    }
    Some(json!({
        "type": "graph",
        "title": title,
        "x": [0.0, 10.0],
        "y": [0.0, 10.0],
        "axes": [names[2], names[3]],
        "series": series,
        "marks": marks,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(card: &Value, label: &str) -> (f64, f64) {
        let m = card["marks"].as_array().unwrap().iter().find(|m| m["label"] == label).unwrap();
        (m["x"].as_f64().unwrap(), m["y"].as_f64().unwrap())
    }

    #[test]
    fn a_price_ceiling_sits_below_equilibrium_with_the_shortage_between() {
        let card = diagram_to_show("draw the graph for the price ceiling", false).expect("ceiling");
        assert_eq!(card["series"][2]["label"], "Price ceiling");
        let (qs, p) = mark(&card, "Qs");
        let (qd, _) = mark(&card, "Qd");
        assert!(p < 5.0 && qs < qd, "below equilibrium, more demanded than supplied");
        let floor = diagram_to_show("dibuja un grafico del precio minimo", true).expect("floor");
        let (qs, p) = mark(&floor, "Qs");
        let (qd, _) = mark(&floor, "Qd");
        assert!(p > 5.0 && qs > qd && floor["series"][2]["label"] == "Precio mínimo");
        assert!(diagram_to_show("the ceiling price of the flat is too high", false).is_none(), "no drawing word, no school word");
        assert!(diagram_to_show("draw a supply and demand graph", false).is_some());
    }

    #[test]
    fn a_shift_in_demand_moves_the_meeting_point_up_and_right() {
        let card = diagram_to_show("for my econ class: what happens to the price when demand increases and supply stays the same?", false).unwrap();
        assert_eq!(card["title"], "Supply and demand: demand rises");
        assert_eq!(card["series"].as_array().unwrap().len(), 3);
        let (q, p) = mark(&card, "E2");
        assert!((q - 6.0).abs() < 1e-9 && (p - 5.8).abs() < 1e-9, "{q} {p}");
        assert_eq!(card["axes"], json!(["Quantity (Q)", "Price (P)"]));
    }

    #[test]
    fn a_fall_in_supply_in_spanish() {
        let card = diagram_to_show("por que si baja la oferta de aceite sube el precio?", true).unwrap();
        assert_eq!(card["title"], "Oferta y demanda: baja la oferta");
        let (q, p) = mark(&card, "E2");
        // S2: P = 2.6 + 0.8Q meets D: P = 9 - 0.8Q at Q = 4, P = 5.8.
        assert!((q - 4.0).abs() < 1e-9 && (p - 5.8).abs() < 1e-9, "{q} {p}");
    }

    #[test]
    fn no_diagram_off_the_subject() {
        assert!(diagram_to_show("what's the price of a ps5 right now", false).is_none());
        assert!(diagram_to_show("the oferta at the supermarket ends today", true).is_none());
        // The plain picture, nothing moved, when nothing changes.
        let card = diagram_to_show("explain supply and demand", false).unwrap();
        assert_eq!(card["series"].as_array().unwrap().len(), 2);
        assert_eq!(diagram_to_show("explain supply and demand more simply", false).unwrap()["series"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_deal_or_a_power_supply_is_not_economics() {
        assert!(diagram_to_show("¿Por qué el precio de esta oferta es tan bajo?", true).is_none());
        assert!(diagram_to_show("¿Qué precio tiene la clase de yoga en oferta?", true).is_none());
        assert!(diagram_to_show("Why is the price of this power supply so high?", false).is_none());
    }

    #[test]
    fn a_price_change_moves_along_the_curve_not_the_curve() {
        for q in ["Why does a higher price reduce demand?", "Why do higher prices lower demand?", "¿Por qué si sube el precio baja la demanda?"] {
            let card = diagram_to_show(q, q.contains('¿')).unwrap();
            assert_eq!(card["series"].as_array().unwrap().len(), 2, "{q}: {}", card["title"]);
        }
        // The price named in the next sentence is not the thing that fell.
        let card = diagram_to_show("Explain it for economics: when demand drops, what happens? Price and quantity please.", false).unwrap();
        assert_eq!(card["title"], "Supply and demand: demand falls");
    }
}
