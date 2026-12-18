//! A change to how a deck looks, made by code: "tema gótico", "darker", "ponlo en
//! verde", "estilo pizarra". The engine rewrote the deck's words for "tema gótico"
//! and the look stayed the same (blind conversation c13, Bloc 2, 11-11). The look
//! is a theme (colours) and a style (fonts and shapes) the viewer already has, so
//! code picks them and the viewer switches at once; no engine, no prompt words.

use crate::app_lang::Lang;

#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// A colour theme id from src/lib/deckThemes.ts.
    pub theme: Option<&'static str>,
    /// A style id from src/lib/slideScene.ts / moreSlideStyles.ts.
    pub style: Option<&'static str>,
}

/// Words that say the message is about the look, not the words.
const LOOK_WORDS: &[&str] = &[
    "estilo", "style", "estil", "stile", "color", "colour", "colores", "colors", "colours", "colors", "fondo", "background", "fons", "diseno",
    "design", "aspecto", "plantilla", "template", "couleur", "couleurs", "cores", "colori",
];
/// Look words only with a colour or style named: "tema"/"theme" are also the topic
/// ("cambia el tema a Napoleón"), "modo" also a way ("hazlo de otro modo").
const LOOK_WORDS_WITH_A_VALUE: &[&str] = &["tema", "theme", "thema", "modo", "mode", "look", "cor"];

const THEMES: &[(&str, &[&str])] = &[
    ("night", &["dark", "darker", "oscuro", "oscura", "oscuros", "negro", "negra", "black", "gotico", "gotica", "gothic", "goth", "noche", "night", "fosc", "fosca", "sombre", "noir", "escuro", "preto", "scuro", "nero"]),
    ("sage", &["green", "verde", "verd", "vert", "verte"]),
    ("tangerine", &["orange", "naranja", "taronja", "laranja", "arancione"]),
    ("wisteria", &["purple", "morado", "morada", "lila", "violet", "violeta", "lilac", "lavender", "lavanda", "roxo", "viola"]),
    ("jasmine", &["yellow", "amarillo", "amarilla", "groc", "jaune", "amarelo", "giallo"]),
    ("paper", &["white", "blanco", "blanca", "plain", "papel", "paper", "blanc", "branco", "bianco"]),
];

const STYLES: &[(&str, &[&str])] = &[
    ("chalkboard", &["chalkboard", "pizarra", "pissarra", "blackboard", "tableau", "lousa", "lavagna"]),
    ("comic", &["comic", "comics", "manga", "tebeo"]),
    ("retro", &["retro", "vintage"]),
    ("minimal", &["minimal", "minimalista", "minimalist", "minimaliste"]),
    ("elegant", &["elegant", "elegante", "gotico", "gotica", "gothic", "goth", "luxury", "lujo"]),
    ("blueprint", &["blueprint"]),
    ("notebook", &["notebook", "cuaderno", "libreta", "llibreta", "cahier", "caderno", "quaderno"]),
    ("newspaper", &["newspaper", "periodico", "diari", "journal", "jornal", "giornale"]),
    // "deixa mais colorido", "ponla más colorida que parece un funeral" (v152-v153, d01, d07).
    ("playful", &["playful", "divertido", "divertida", "fun", "funny", "infantil", "kids", "ninos", "nens", "amusant", "colorido", "colorida", "colorful", "colourful", "coloreado", "colorit", "colorista", "colore", "colores", "vivos", "alegre"]),
    ("tech", &["tech", "tecnologico", "tecnologica", "futurista", "futuristic", "futuriste", "techy", "cyber"]),
    ("bold", &["bold", "atrevido", "llamativo", "llamativa", "impactante"]),
    ("sticky", &["postit", "sticky"]),
    ("classic", &["classic", "clasico", "clasica", "classique", "classico"]),
];

/// Words that make a look word about the content instead: "explain the theme of the
/// poem", "what style is this painting", "el tema principal".
const ABOUT_CONTENT: &[&str] = &[
    "explain", "explica", "que", "what", "which", "cual", "quin", "why", "por", "principal", "main", "poem", "poema", "novel", "novela", "book", "libro",
    "painting", "cuadro", "author", "autor", "artist", "artista", "writing", "escritura", "music", "musica",
];

/// The look asked for, or None when the message is not about the deck's look.
/// Some(Look { theme: None, style: None }) means "about the look, but no look named":
/// the viewer opens its style panel.
pub fn asked(message: &str) -> Option<Look> {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    if words.is_empty() || words.len() > 14 || words.iter().any(|w| ABOUT_CONTENT.contains(w)) {
        return None;
    }
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    let theme = THEMES.iter().find(|(_, names)| has(names)).map(|(id, _)| *id);
    let style = STYLES.iter().find(|(_, names)| has(names)).map(|(id, _)| *id);
    // A colourful look said alone ("deixa mais colorido") is about the look.
    let colourful = ["colorido", "colorida", "colorful", "colourful", "coloreado", "colorit", "colorista"].iter().any(|c| words.contains(c));
    let about_look = colourful || has(LOOK_WORDS) || (has(LOOK_WORDS_WITH_A_VALUE) && (theme.is_some() || style.is_some()));
    // "darker", "en modo oscuro", "make it green" said of the deck: a colour alone
    // is enough when the message is short; anything else needs a look word.
    let colour_alone = theme.is_some() && words.len() <= 6;
    if !(about_look || colour_alone || (style.is_some() && words.len() <= 5)) {
        return None;
    }
    // A style word alone in a long message ("a fun fact on slide 2") is content.
    if !about_look && theme.is_none() && style.is_some() && words.len() > 5 {
        return None;
    }
    Some(Look { theme, style })
}

fn names(look: &Look) -> String {
    let theme = look.theme.map(|t| match t {
        "night" => "Night",
        "sage" => "Sage",
        "tangerine" => "Tangerine",
        "wisteria" => "Wisteria",
        "jasmine" => "Jasmine",
        _ => "Plain",
    });
    let style = look.style.map(|s| {
        let mut name = s.to_string();
        name[..1].make_ascii_uppercase();
        if name == "Sticky" {
            "Sticky notes".to_string()
        } else {
            name
        }
    });
    match (theme, style) {
        (Some(t), Some(s)) => format!("{s} + {t}"),
        (Some(t), None) => t.to_string(),
        (None, Some(s)) => s,
        (None, None) => String::new(),
    }
}

/// What the reply says, in the person's language.
pub fn note(lang: Lang, look: &Look) -> String {
    let name = names(look);
    if name.is_empty() {
        return match lang {
            Lang::Es => "He abierto el panel Estilo junto a las diapositivas: ahí eliges colores y estilo, y ves cada uno antes de quedártelo.".into(),
            Lang::Ca => "He obert el panell Estil al costat de les diapositives: allà tries colors i estil, i veus cadascun abans de quedar-te'l.".into(),
            Lang::Fr => "J'ai ouvert le panneau Style à côté des diapos : choisis les couleurs et le style, et vois chacun avant de le garder.".into(),
            Lang::Pt => "Abri o painel Estilo ao lado dos slides: escolhe as cores e o estilo, e vê cada um antes de ficar com ele.".into(),
            Lang::It => "Ho aperto il pannello Stile accanto alle slide: scegli colori e stile, e vedi ognuno prima di tenerlo.".into(),
            Lang::De => "Ich habe das Stil-Fenster neben den Folien geöffnet: Dort wählst du Farben und Stil und siehst jeden vorher.".into(),
            Lang::Nl => "Ik heb het paneel Stijl naast de dia's geopend: kies daar kleuren en een stijl, en bekijk elke stijl voordat je hem houdt.".into(),
            Lang::En => "I opened the Style panel next to the slides: pick colours and a style there, and see each one before you keep it.".into(),
        };
    }
    match lang {
        Lang::Es => format!("Hecho: las diapositivas usan ahora el aspecto {name}. El texto no ha cambiado. Puedes probar otros con el botón Estilo."),
        Lang::Ca => format!("Fet: les diapositives fan servir ara l'aspecte {name}. El text no ha canviat. Pots provar-ne d'altres amb el botó Estil."),
        Lang::Fr => format!("C'est fait : les diapos utilisent maintenant le style {name}. Le texte n'a pas changé. Essaie-en d'autres avec le bouton Style."),
        Lang::Pt => format!("Feito: os slides usam agora o visual {name}. O texto não mudou. Podes experimentar outros no botão Estilo."),
        Lang::It => format!("Fatto: le slide ora usano lo stile {name}. Il testo non è cambiato. Puoi provarne altri con il pulsante Stile."),
        Lang::De => format!("Erledigt: Die Folien nutzen jetzt den Stil {name}. Der Text ist gleich geblieben. Andere probierst du über die Schaltfläche Stil."),
        Lang::Nl => format!("Klaar: de dia's hebben nu de stijl {name}. De tekst is hetzelfde gebleven. Probeer andere met de knop Stijl."),
        Lang::En => format!("Done: the slides now use the {name} look. The words are the same. Try others with the Style button."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_asked_for() {
        assert_eq!(asked("tema gótico"), Some(Look { theme: Some("night"), style: Some("elegant") }));
        assert_eq!(asked("make it darker"), Some(Look { theme: Some("night"), style: None }));
        assert_eq!(asked("ponlo en verde"), Some(Look { theme: Some("sage"), style: None }));
        assert_eq!(asked("estilo pizarra porfa"), Some(Look { theme: None, style: Some("chalkboard") }));
        assert_eq!(asked("en modo oscuro"), Some(Look { theme: Some("night"), style: None }));
        assert_eq!(asked("cambia el diseño, no me gusta"), Some(Look { theme: None, style: None }));
        assert_eq!(asked("change the colours to purple"), Some(Look { theme: Some("wisteria"), style: None }));
        assert_eq!(asked("deixa mais colorido, ta muito sem graça"), Some(Look { theme: None, style: Some("playful") }));
    }

    #[test]
    fn content_is_not_a_look() {
        for not in [
            "cambia el tema a napoleón",
            "hazlo de otro modo",
            "look at slide 3 again",
            "explain the theme of the poem",
            "what style is this painting",
            "el tema principal de la novela",
            "add a fun fact on slide 2 about volcanoes",
            "less text",
            "add a slide about the black death",
            "más simple",
            "in english",
        ] {
            assert_eq!(asked(not), None, "{not}");
        }
    }

    #[test]
    fn the_note_names_the_look() {
        let n = note(Lang::Es, &Look { theme: Some("night"), style: Some("elegant") });
        assert!(n.contains("Elegant + Night") && n.contains("Estilo"));
        assert!(note(Lang::En, &Look { theme: None, style: None }).contains("Style panel"));
    }
}
