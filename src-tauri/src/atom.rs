//! Bohr models drawn from facts the app holds: an element named in the
//! message gives its protons, neutrons and electron shells, and the screen
//! draws the nucleus and the electrons on their shells. Nothing is left for an
//! engine to invent. The first 36 elements: to calcium the 2-8-8 rule taught at
//! school holds, and from there the shells are written out, as the third fills late.

use serde_json::{json, Value};

/// (symbol, English, Spanish, mass number of the commonest isotope)
const ELEMENTS: [(&str, &str, &str, u32); 36] = [
    ("H", "hydrogen", "hidrógeno", 1),
    ("He", "helium", "helio", 4),
    ("Li", "lithium", "litio", 7),
    ("Be", "beryllium", "berilio", 9),
    ("B", "boron", "boro", 11),
    ("C", "carbon", "carbono", 12),
    ("N", "nitrogen", "nitrógeno", 14),
    ("O", "oxygen", "oxígeno", 16),
    ("F", "fluorine", "flúor", 19),
    ("Ne", "neon", "neón", 20),
    ("Na", "sodium", "sodio", 23),
    ("Mg", "magnesium", "magnesio", 24),
    ("Al", "aluminium", "aluminio", 27),
    ("Si", "silicon", "silicio", 28),
    ("P", "phosphorus", "fósforo", 31),
    ("S", "sulfur", "azufre", 32),
    ("Cl", "chlorine", "cloro", 35),
    ("Ar", "argon", "argón", 40),
    ("K", "potassium", "potasio", 39),
    ("Ca", "calcium", "calcio", 40),
    ("Sc", "scandium", "escandio", 45),
    ("Ti", "titanium", "titanio", 48),
    ("V", "vanadium", "vanadio", 51),
    ("Cr", "chromium", "cromo", 52),
    ("Mn", "manganese", "manganeso", 55),
    ("Fe", "iron", "hierro", 56),
    ("Co", "cobalt", "cobalto", 59),
    ("Ni", "nickel", "níquel", 58),
    ("Cu", "copper", "cobre", 63),
    ("Zn", "zinc", "cinc", 64),
    ("Ga", "gallium", "galio", 69),
    ("Ge", "germanium", "germanio", 74),
    ("As", "arsenic", "arsénico", 75),
    ("Se", "selenium", "selenio", 80),
    ("Br", "bromine", "bromo", 79),
    ("Kr", "krypton", "kriptón", 84),
];

/// The shells from scandium (21) on.
const LATER_SHELLS: [[usize; 4]; 16] = [
    [2, 8, 9, 2], [2, 8, 10, 2], [2, 8, 11, 2], [2, 8, 13, 1], [2, 8, 13, 2], [2, 8, 14, 2], [2, 8, 15, 2], [2, 8, 16, 2],
    [2, 8, 18, 1], [2, 8, 18, 2], [2, 8, 18, 3], [2, 8, 18, 4], [2, 8, 18, 5], [2, 8, 18, 6], [2, 8, 18, 7], [2, 8, 18, 8],
];

/// The atomic number of the element a message asks to see as an atom:
/// "draw the Bohr model of sodium", "dibuja el átomo de oxígeno". None when no
/// element of the first 36 is named, or nothing asks for a drawing.
pub fn atom_asked(message: &str) -> Option<usize> {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    const MADE: &[&str] = &["web", "webpage", "website", "html", "app", "pagina", "codigo", "code", "python", "javascript", "3d"];
    if has(MADE) {
        return None;
    }
    let bohr = has(&["bohr"]);
    // Its parts name an atom too: "un dibujo del helio con el núcleo y los electrones".
    let atom = has(&["atom", "atoms", "atomo", "atomos", "shells", "capas", "orbitas", "electrones", "electrons", "nucleo", "nucleus"]);
    const DRAW: &[&str] = &[
        "draw", "dibuja", "dibujame", "dibujalo", "dibujala", "dibujalos", "dibujalas", "dibujamelo", "dibujamela", "diagram", "diagrama", "model", "modelo", "sketch", "esquema", "show", "muestrame",
        "representa", "picture", "imagen", "look", "looks", "dibujar", "dibujo", "pinta", "pintame", "ve", "ves", "muestra", "ensena", "ensename",
    ];
    // Made with its shells is drawn too: "hazme el átomo de oxígeno con sus
    // capas de electrones" (robot, 2026-10-30).
    let made_with_shells = has(&["make", "hazme", "haz", "create", "crea", "creame"])
        && has(&["atom", "atomo"])
        && has(&["shells", "capas", "orbitas", "electron", "electrons", "electrones"]);
    if !(bohr || (atom && (has(DRAW) || words.iter().any(|w| crate::routing::draw_word(w)))) || made_with_shells) {
        return None;
    }
    // "An atom" on its own, not one of an element past the table: "a gold atom",
    // "el átomo de oro" must not come back as carbon.
    let named_atom = words.iter().enumerate().any(|(i, w)| {
        matches!(*w, "atom" | "atomo")
            && (i == 0 || matches!(words[i - 1], "a" | "an" | "the" | "un" | "el" | "me" | "one" | "uno"))
            && !matches!(words.get(i + 1).copied(), Some("of" | "de" | "del"))
    });
    ELEMENTS.iter().position(|(_, en, es, _)| {
        let es = crate::routing::normalize(es);
        let en_alt = if *en == "aluminium" { "aluminum" } else if *en == "sulfur" { "sulphur" } else { en };
        let es_alt = match es.as_str() { "cinc" => "zinc", "kripton" => "cripton", other => other };
        words.iter().any(|w| w == en || *w == es || *w == en_alt || *w == es_alt)
    }).map(|i| i + 1)
    // Carbon, the one that shows two shells.
    .or(named_atom.then_some(6))
}

/// The card: the element's name in the person's language, its particles,
/// and how many electrons sit on each shell (2, 8, 8, 2).
pub fn card(z: usize, spanish: bool) -> Option<Value> {
    let (symbol, en, es, mass) = *ELEMENTS.get(z.checked_sub(1)?)?;
    let mut left = z;
    let mut shells = Vec::new();
    if z > 20 {
        shells.extend(LATER_SHELLS[z - 21]);
    } else {
        for capacity in [2, 8, 8, 2] {
            if left == 0 {
                break;
            }
            let here = left.min(capacity);
            shells.push(here);
            left -= here;
        }
    }
    let mut name = if spanish { es.to_string() } else { en.to_string() };
    if let Some(first) = name.get(..1) {
        name = first.to_uppercase() + &name[1..];
    }
    Some(json!({
        "type": "atom",
        "title": if spanish { format!("Modelo de Bohr: {name}") } else { format!("Bohr model: {name}") },
        "element": name,
        "symbol": symbol,
        "protons": z,
        "neutrons": mass as usize - z,
        "shells": shells,
        "words": if spanish {
            json!({ "protons": "protones", "neutrons": "neutrones", "electrons": "electrones", "shell": "capa" })
        } else {
            json!({ "protons": "protons", "neutrons": "neutrons", "electrons": "electrons", "shell": "shell" })
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_atom_to_draw_names_its_element() {
        assert_eq!(atom_asked("draw the Bohr model of sodium"), Some(11));
        assert_eq!(atom_asked("dibuja el átomo de oxígeno"), Some(8));
        assert_eq!(atom_asked("modelo de Bohr del calcio"), Some(20));
        assert_eq!(atom_asked("show me a diagram of a carbon atom"), Some(6));
        assert_eq!(atom_asked("make me a magnesium atom with its electron shells"), Some(12));
        assert_eq!(atom_asked("haz el átomo de sodio con sus capas"), Some(11));
        assert_eq!(atom_asked("enseñame el atomo de hierro, como se ve por dentro"), Some(26));
        assert_eq!(atom_asked("draw a zinc atom"), Some(30));
        for not in ["what is the bohr model?", "how many protons does sodium have?", "draw a gold atom", "dibuja el átomo de oro", "make a web page about the oxygen atom"] {
            assert_eq!(atom_asked(not), None, "{not}");
        }
        assert_eq!(atom_asked("draw an atom"), Some(6));
        assert_eq!(atom_asked("dibuja un átomo"), Some(6));
    }

    #[test]
    fn shells_fill_two_eight_eight() {
        let sodium = card(11, false).unwrap();
        assert_eq!(sodium["shells"], json!([2, 8, 1]));
        assert_eq!(sodium["neutrons"], json!(12));
        assert_eq!(card(20, true).unwrap()["shells"], json!([2, 8, 8, 2]));
        assert_eq!(card(1, true).unwrap()["element"], "Hidrógeno");
        assert_eq!(card(26, true).unwrap()["shells"], json!([2, 8, 14, 2]));
        assert_eq!(card(29, false).unwrap()["shells"], json!([2, 8, 18, 1]));
        assert_eq!(card(26, false).unwrap()["neutrons"], json!(30));
        for (z, shells) in LATER_SHELLS.iter().enumerate() {
            assert_eq!(shells.iter().sum::<usize>(), z + 21);
        }
        assert!(card(37, false).is_none());
    }
}
