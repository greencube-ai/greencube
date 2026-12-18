//! Country, team and city names in the reply's language. Online answers are written from
//! sources that are mostly English, and a small engine copies the names: "Spain ganó la
//! Eurocopa... Germany tiene tres títulos... Soviet Union" (Hector, 18 Nov). The code puts them
//! in Spanish or Catalan; no prompt words, any engine. Only whole capitalised words in prose:
//! links, file names and anything glued to `/ _ . -` stay as they are.

const NAMES: &[(&str, &str, &str)] = &[
    // English, Spanish, Catalan. Longer names first so "West Germany" wins over "Germany".
    ("West Germany", "Alemania Occidental", "Alemanya Occidental"),
    ("East Germany", "Alemania Oriental", "Alemanya Oriental"),
    ("Soviet Union", "Unión Soviética", "Unió Soviètica"),
    ("Northern Ireland", "Irlanda del Norte", "Irlanda del Nord"),
    ("Republic of Ireland", "República de Irlanda", "República d'Irlanda"),
    ("United States", "Estados Unidos", "Estats Units"),
    ("United Kingdom", "Reino Unido", "Regne Unit"),
    ("Czech Republic", "República Checa", "República Txeca"),
    ("South Korea", "Corea del Sur", "Corea del Sud"),
    ("North Korea", "Corea del Norte", "Corea del Nord"),
    ("South Africa", "Sudáfrica", "Sud-àfrica"),
    ("New Zealand", "Nueva Zelanda", "Nova Zelanda"),
    ("Saudi Arabia", "Arabia Saudí", "Aràbia Saudita"),
    ("New York", "Nueva York", "Nova York"),
    ("Czechoslovakia", "Checoslovaquia", "Txecoslovàquia"),
    ("Yugoslavia", "Yugoslavia", "Iugoslàvia"),
    ("Netherlands", "Países Bajos", "Països Baixos"),
    ("Switzerland", "Suiza", "Suïssa"),
    ("Germany", "Alemania", "Alemanya"),
    ("England", "Inglaterra", "Anglaterra"),
    ("Scotland", "Escocia", "Escòcia"),
    ("Wales", "Gales", "Gal·les"),
    ("Ireland", "Irlanda", "Irlanda"),
    ("Spain", "España", "Espanya"),
    ("France", "Francia", "França"),
    ("Italy", "Italia", "Itàlia"),
    ("Greece", "Grecia", "Grècia"),
    ("Denmark", "Dinamarca", "Dinamarca"),
    ("Russia", "Rusia", "Rússia"),
    ("Belgium", "Bélgica", "Bèlgica"),
    ("Sweden", "Suecia", "Suècia"),
    ("Norway", "Noruega", "Noruega"),
    ("Finland", "Finlandia", "Finlàndia"),
    ("Iceland", "Islandia", "Islàndia"),
    ("Poland", "Polonia", "Polònia"),
    ("Croatia", "Croacia", "Croàcia"),
    ("Turkey", "Turquía", "Turquia"),
    ("Ukraine", "Ucrania", "Ucraïna"),
    ("Hungary", "Hungría", "Hongria"),
    ("Romania", "Rumanía", "Romania"),
    ("Brazil", "Brasil", "Brasil"),
    ("Mexico", "México", "Mèxic"),
    ("Japan", "Japón", "Japó"),
    ("Morocco", "Marruecos", "el Marroc"),
    ("Egypt", "Egipto", "Egipte"),
    ("Canada", "Canadá", "Canadà"),
    ("Holland", "Holanda", "Holanda"),
    ("London", "Londres", "Londres"),
    ("Berlin", "Berlín", "Berlín"),
    ("Paris", "París", "París"),
    ("Rome", "Roma", "Roma"),
    ("Lisbon", "Lisboa", "Lisboa"),
    ("Brussels", "Bruselas", "Brussel·les"),
    ("Munich", "Múnich", "Munic"),
    ("Moscow", "Moscú", "Moscou"),
    ("Athens", "Atenas", "Atenes"),
    ("Geneva", "Ginebra", "Ginebra"),
    ("Copenhagen", "Copenhague", "Copenhaguen"),
    ("Vienna", "Viena", "Viena"),
    ("Prague", "Praga", "Praga"),
    ("Warsaw", "Varsovia", "Varsòvia"),
    ("Stockholm", "Estocolmo", "Estocolm"),
];

/// `text` with English names in Spanish ("es") or Catalan ("ca"); unchanged for any other
/// language. Returns None when nothing changed.
pub fn localized(text: &str, lang: &str) -> Option<String> {
    if !matches!(lang, "es" | "ca") {
        return None;
    }
    // A source's title is the page's own name: "List of United States cities by population" came
    // out as "List of Estados Unidos cities" in a deck's sources line (Breaker R9-16, m19, 20 Nov).
    // Link texts and the sources line stay as they are.
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut prose = String::new();
    let flush = |prose: &mut String, out: &mut String, changed: &mut bool| {
        match localized_prose(prose, lang) {
            Some(local) => {
                out.push_str(&local);
                *changed = true;
            }
            None => out.push_str(prose),
        }
        prose.clear();
    };
    for line in text.split_inclusive('\n') {
        let head = line.trim_start().trim_start_matches(['*', '_']);
        if ["Sources:", "Fuentes:", "Fonts:", "Fonts :"].iter().any(|l| head.starts_with(l)) {
            flush(&mut prose, &mut out, &mut changed);
            out.push_str(line);
            continue;
        }
        let mut rest = line;
        while let Some(open) = rest.find('[') {
            let Some(mid) = rest[open..].find("](") else { break };
            let Some(close) = rest[open + mid..].find(')') else { break };
            let end = open + mid + close + 1;
            prose.push_str(&rest[..open]);
            flush(&mut prose, &mut out, &mut changed);
            out.push_str(&rest[open..end]);
            rest = &rest[end..];
        }
        prose.push_str(rest);
    }
    flush(&mut prose, &mut out, &mut changed);
    changed.then_some(out)
}

fn localized_prose(text: &str, lang: &str) -> Option<String> {
    let column = match lang {
        "es" => 1,
        "ca" => 2,
        _ => return None,
    };
    let mut out = text.to_string();
    let mut changed = false;
    for row in NAMES {
        let (from, to) = (row.0, if column == 1 { row.1 } else { row.2 });
        if from == to || !out.contains(from) {
            continue;
        }
        let mut rebuilt = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(at) = rest.find(from) {
            let before = rest[..at].chars().next_back();
            let after = rest[at + from.len()..].chars().next();
            let glued = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '/' | '.' | '-' | '@' | '\\' | '=' | '%'));
            // "Paris." at the end of a sentence is prose; "Paris.html" is not.
            let after_is_word_end = after.is_none_or(|c| !glued(Some(c)) || (c == '.' && rest[at + from.len() + 1..].chars().next().is_none_or(|n| !n.is_alphanumeric())));
            rebuilt.push_str(&rest[..at]);
            if !glued(before) && after_is_word_end {
                rebuilt.push_str(to);
                changed = true;
            } else {
                rebuilt.push_str(from);
            }
            rest = &rest[at + from.len()..];
        }
        rebuilt.push_str(rest);
        out = rebuilt;
    }
    changed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::localized;

    #[test]
    fn english_names_in_a_spanish_answer_become_spanish() {
        let answer = "**Spain** ganó la Eurocopa. **Germany** tiene tres títulos. El **Soviet Union** ganó en 1960. La final en Berlin.";
        assert_eq!(localized(answer, "es").unwrap(), "**España** ganó la Eurocopa. **Alemania** tiene tres títulos. El **Unión Soviética** ganó en 1960. La final en Berlín.");
        assert_eq!(localized("West Germany won in 1972", "es").unwrap(), "Alemania Occidental won in 1972", "the longer name first");
        assert!(localized("Spain won Euro 2024", "en").is_none(), "an English answer stays English");
        assert_eq!(localized("Espanya va guanyar; Germany té tres títols", "ca").unwrap(), "Espanya va guanyar; Alemanya té tres títols");
    }

    #[test]
    fn links_and_file_names_keep_their_names() {
        let text = "Fuente: https://en.wikipedia.org/wiki/Spain_national_football_team y Spain.pdf, Paris.html; vive en Paris.";
        assert_eq!(localized(text, "es").unwrap(), "Fuente: https://en.wikipedia.org/wiki/Spain_national_football_team y Spain.pdf, Paris.html; vive en París.");
        assert!(localized("Spaniards and Englandia", "es").is_none(), "only whole words");
        let deck = "Madrid es la capital de Spain.

*Fuentes: [List of United States cities by population](https://en.wikipedia.org/wiki/List_of_United_States_cities_by_population) · [Spain Cities by Population 2026](https://worldpopulationreview.com/countries/spain/cities)*";
        let local = localized(deck, "es").unwrap();
        assert!(local.starts_with("Madrid es la capital de España."), "{local}");
        assert!(local.contains("[List of United States cities by population]") && local.contains("[Spain Cities by Population 2026]"), "{local}");
        assert_eq!(localized("Lo dice [Spain in numbers](https://x.org) y Germany también.", "es").unwrap(), "Lo dice [Spain in numbers](https://x.org) y Alemania también.");
    }
}
