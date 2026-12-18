//! What kind of visual a message asks for, read by code in any of the
//! languages people write to GreenCube in: a drawing that teaches (a diagram,
//! a graph, a chart, a concept map), a picture (art, made in Images), or
//! neither. And whether the message says WHAT to show, or leans on the chat:
//! "can u use graphs to help me learn", after a question about radical
//! functions, drew nothing because no rule read the chat before it (Hector,
//! 2026-11-06). The drawing itself is always made by code (see `graph`,
//! `flow`, `templates`, `concept_map`): this only says that one is wanted.

use crate::routing::normalize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visual {
    /// Nothing visual asked for.
    None,
    /// Asked NOT to draw: "no diagrams, just explain", "sin dibujos".
    Refused,
    /// A drawing that teaches: a diagram, graph, chart, scheme, concept map.
    Diagram,
    /// Something drawn, not said which kind: "draw it", "a picture of the
    /// heart". A picture unless the subject is something studied.
    Drawing,
}

/// Words for a drawing that teaches. A diagram is never art: nobody asks
/// Images for a "diagram of photosynthesis".
const DIAGRAM: &[&str] = &[
    // English
    "diagram", "diagrams", "graph", "graphs", "chart", "charts", "flowchart", "flowcharts", "mindmap", "infographic", "visual", "visuals", "visually", "visualize", "visualise",
    "visualization", "visualisation", "schematic", "scheme", "histogram", "histograms", "histograma", "histogramas", "histogramme", "histogramm", "istogramma",
    // Spanish
    "diagrama", "diagramas", "grafica", "graficas", "grafico", "graficos", "graficar", "graficame", "graficalo", "graficala", "esquema", "esquemas", "infografia", "visualmente", "visualizar",
    "visualizarlo", "visualizarla", "representalo", "representala", "representame",
    // French
    "diagramme", "diagrammes", "schema", "schemas", "graphique", "graphiques", "visuel", "visuellement",
    // German
    "diagramm", "diagramme", "grafik", "grafiken", "schaubild", "skizze", "schaltplan",
    // Portuguese
    "diagramas", "grafico", "esquema",
    // Italian
    "diagramma", "diagrammi", "grafici", "schemi",
];

/// Two-word names for one: "mind map", "mapa conceptual", "carte mentale".
const DIAGRAM_PHRASES: &[&str] = &[
    "timeline", "timelines", "time line", "linea del tiempo", "linea de tiempo", "lineas del tiempo", "eje cronologico", "eje del tiempo", "frise chronologique", "zeitstrahl", "zeitleiste",
    "linha do tempo", "linea del tempo", "me lo representas", "me la representas", "me los representas", "lo representas", "representalo", "representala",
    "mind map", "concept map", "mapa conceptual", "mapa mental", "mapas conceptuales", "mapas mentales", "carte mentale", "mappa concettuale", "mappa mentale", "visual aid", "flow chart",
];

/// Drawing verbs and picture nouns: a drawing of some kind.
fn drawing_word(word: &str) -> bool {
    crate::routing::draw_word(word)
        || matches!(
            word,
            "drawing" | "drawings" | "sketch" | "sketches" | "picture" | "pictures" | "pic" | "pics" | "image" | "images" | "illustration" | "illustrate" | "imagen" | "imagenes" | "dibujo"
                | "dibujos" | "ilustracion" | "ilustra" | "ilustrame" | "dessin" | "dessine" | "dessiner" | "dessinez" | "dessine-moi" | "zeichne" | "zeichnen" | "zeichnung" | "bild" | "desenho"
                | "desenha" | "desenhe" | "desenhar" | "imagem" | "disegno" | "disegna" | "disegnare" | "immagine"
        )
}

/// "The plot of the novel", "a plot twist": the story, not a graph.
fn plot_is_a_graph(words: &[&str], at: usize) -> bool {
    let before = at.checked_sub(1).map(|i| words[i]);
    let after = words.get(at + 1).copied();
    !(matches!(before, Some("the" | "a" | "main" | "story")) && !matches!(after, Some("y" | "f" | "x")) || matches!(after, Some("twist" | "twists" | "of" | "line" | "holes")))
}

/// Asking whether it can, or complaining it does not: "can u not make
/// diagrams?", "why can't you draw", "¿no puedes hacer gráficas?". A request.
fn asks_why_not(spaced: &str) -> bool {
    [
        " can u not ", " can you not ", " cant you ", " can t you ", " cant u ", " can t u ", " couldnt you ", " couldn t you ", " why cant ", " why can t ", " why dont you ", " why don t you ",
        " you cant ", " you can t ", " u cant ", " u can t ", " no puedes ", " no podes ", " no sabes ", " no podrias ", " por que no ", " no se puede ", " tu ne peux pas ", " kannst du nicht ",
        " nao consegue ", " non puoi ",
    ]
    .iter()
    .any(|p| spaced.contains(p))
}

/// Words that say no to what follows: "no diagrams", "don't draw", "sin dibujos".
const NOT: &[&str] = &["no", "not", "dont", "never", "without", "sin", "nunca", "ni", "sans", "pas", "ohne", "kein", "keine", "keinen", "nicht", "sem", "nao", "senza", "non", "stop"];

/// Verbs and turns that ask for something to be made or shown.
const ASKING: &[&str] = &[
    "draw", "drew", "make", "show", "create", "give", "plot", "sketch", "graph", "chart", "map", "can", "could", "would", "pls", "please", "need", "want", "label", "visualize", "visualise",
    "hazme", "haz", "hacer", "dibuja", "dibujame", "dibujalo", "dibujala", "muestra", "muestrame", "ensename", "puedes", "podrias", "quiero", "necesito", "dame", "grafica", "graficame",
    "representa", "representame", "fais", "dessine", "montre", "peux", "zeichne", "mach", "zeig", "kannst", "faz", "desenha", "desenhe", "mostra", "pode", "fammi", "disegna", "mostrami", "puoi",
];

/// Talk about a visual, not a request for one: what one is, an idiom, one the
/// person made, thanks for one already drawn. "what is a diagram", "graph
/// theory", "chart a course", "thanks that diagram helped".
/// A drawing complained about, not asked for: "why did u give me a diagram of a dna helix?" drew the helix a second
/// time (Hector, 0.1.52, 5 Dec). Asking why one is there, or saying it was not wanted, is a no.
fn complains_about_a_drawing(words: &[&str], spaced: &str) -> bool {
    let names_one = words.iter().any(|w| DIAGRAM.contains(w) || drawing_word(w) || matches!(*w, "image" | "imagen" | "imatge" | "picture" | "pic" | "foto" | "photo"));
    if !names_one {
        return false;
    }
    const WHY: &[&str] = &[
        " why did you ", " why did u ", " why d you ", " why have you ", " why u ", " why would you ", " why is there ", " why s there ", " whats with the ", " what s with the ",
        " i didn t ask", " i didnt ask", " i did not ask", " i never asked", " who asked for ", " not what i asked", " didn t want ", " didnt want ", " wrong diagram", " wrong drawing",
        " por que me has ", " porque me has ", " por que has ", " porque has ", " pq me has ", " xq me has ", " por que sale ", " porque sale ", " por que aparece ", " a que viene ",
        " no te he pedido", " no he pedido", " no te pedi", " quien te ha pedido", " no lo he pedido", " per que m has ", " perque m has ", " per que has ", " no t he demanat",
        " qui t ha demanat", " pourquoi tu m as ", " pourquoi as tu ",
    ];
    WHY.iter().any(|p| spaced.contains(p))
}

fn about_not_asking(words: &[&str], spaced: &str) -> bool {
    const IDIOMS: &[&str] = &[
        " graph theory ", " teoria de grafos ", " graph paper ", " papel milimetrado ", " chart a course ", " off the charts ", " top of the charts ", " i made ", " i drew ", " my diagram ",
        " my drawing ", " my graph ", " mi esquema ", " mi diagrama ", " mi dibujo ", " mi grafica ", " this diagram ", " este esquema ", " este diagrama ", " used for ", " se usa ", " sirve ",
        // Drawing as a hobby, said about oneself: "me gusta el voley y dibujar" in a letter's
        // details was sent to the Images tab (robot, documents, 11-12).
        " me gusta dibujar", " y dibujar ", " me encanta dibujar", " i like drawing", " i like to draw", " i love drawing", " i love to draw",
        " and drawing ", " m agrada dibuixar", " i dibuixar ", " j aime dessiner", " gosto de desenhar", " e desenhar ", " mi piace disegnare",
    ];
    if IDIOMS.iter().any(|p| spaced.contains(p)) {
        return true;
    }
    // "chart a new course for the garden": to chart a course is to plan one.
    if words.windows(4).any(|w| w[0] == "chart" && w[1..].contains(&"course")) {
        return true;
    }
    // Which kind of chart, or how two differ: a question, not an ask.
    const COMPARE: &[&str] = &[" difference between ", " differences between ", " diferencia entre ", " diferencias entre ", " which type ", " what type ", " what kind ", " que tipo ", " q tipo ", " cual es mejor ", " es mejor para ", " better for ", " vs ", " versus "];
    let ask_verb = words.iter().any(|w| matches!(*w, "draw" | "show" | "make" | "dibuja" | "dibujame" | "muestra" | "muestrame" | "hazme" | "haz" | "dessine" | "zeichne"));
    if COMPARE.iter().any(|p| spaced.contains(p)) && !ask_verb {
        return true;
    }
    // How to make one oneself, in a tool or by hand: instructions, not a drawing.
    const HOW_TO: &[&str] = &[" how do i ", " how do you ", " how to ", " how can i ", " how should i ", " como hago ", " como se hace ", " como puedo ", " como hacer ", " comment faire ", " wie mache "];
    let draw_or_show = words.iter().any(|w| matches!(*w, "draw" | "show" | "dibuja" | "dibujame" | "dibujalo" | "muestra" | "muestrame" | "ensename" | "dessine" | "zeichne"));
    if HOW_TO.iter().any(|p| spaced.contains(p)) && !draw_or_show {
        return true;
    }
    const THANKS: &[&str] = &["thanks", "thank", "thx", "ty", "gracias", "merci", "danke", "obrigado", "obrigada", "grazie", "perfect", "perfecto", "great", "genial", "nice", "cool"];
    if words.iter().take(3).any(|w| THANKS.contains(w) || matches!(*w, "thx" | "thnx" | "tysm" | "grax" | "graciass")) && !words.iter().skip(1).any(|w| ASKING.contains(w) && !matches!(*w, "graph" | "chart" | "map")) {
        return true;
    }
    // A question that asks for nothing to be made or shown is about the thing:
    // "who invented the pie chart", "should i use a histogram or a bar chart",
    // "q gráfico uso para comparar…", "cómo se llama el diagrama de espina de pez".
    const OPENS_A_QUESTION: &[&str] = &[
        "who", "when", "which", "why", "where", "should", "is", "are", "does", "do", "whats", "what", "how", "quien", "cuando", "cual", "cuales", "por", "q", "que", "como", "donde", "debo",
        "deberia", "es", "son", "c", "qui", "quand", "quel", "quelle", "pourquoi", "comment", "wer", "wann", "welche", "welches", "warum", "wie", "quem", "quando", "qual", "chi", "quale", "perche",
    ];
    const MAKE_OR_SHOW: &[&str] = &[
        "draw", "drew", "make", "show", "create", "give", "sketch", "see", "visualize", "visualise", "hazme", "haz", "hacer", "hacerme", "dibuja", "dibujame", "dibujalo", "muestra",
        "muestrame", "ensename", "crea", "creame", "dame", "ver", "verlo", "representa", "representame", "grafica", "graficame", "fais", "dessine", "montre", "zeichne", "mach", "zeig", "faz",
        "desenha", "desenhe", "mostra", "fammi", "disegna", "mostrami", "label", "etiqueta", "there", "have", "got", "hay", "tienes", "tenes", "existe",
    ];
    let looks_like = [" look like ", " looks like ", " se ve ", " aspecto ", " forma tiene ", " looks ", " look "].iter().any(|p| spaced.contains(p));
    // "how do vaccines work? add a drawing", "¿por qué hay mareas? con un
    // esquema": the question is the subject, and the drawing is asked for.
    const ADD: &[&str] = &["add", "include", "attach", "put", "anade", "anademe", "incluye", "pon", "ponle", "ponme", "afegeix", "ajoute", "adiciona", "inclui"];
    let with_one = words.windows(3).any(|w| {
        matches!(w[0], "with" | "con" | "amb" | "avec" | "com" | "mit" | "plus" | "y" | "and" | "i")
            && matches!(w[1], "a" | "an" | "un" | "una" | "uno" | "um" | "uma" | "ein" | "eine" | "einem" | "einer")
            && (drawing_word(w[2]) || DIAGRAM.contains(&w[2]))
    });
    // Told to add one, not asking whether to: "should i add a diagram" is advice.
    let adds_one = words.iter().enumerate().any(|(k, w)| {
        ADD.contains(w) && !(k > 0 && matches!(words[k - 1], "i" | "should" | "to" | "we" | "you" | "can" | "could" | "debo" | "deberia" | "puedo" | "tengo"))
    }) && words.iter().any(|w| drawing_word(w) || DIAGRAM.contains(w));
    if words.first().is_some_and(|w| OPENS_A_QUESTION.contains(w)) && !words.iter().any(|w| MAKE_OR_SHOW.contains(w)) && !looks_like && !with_one && !adds_one {
        return true;
    }
    // Tips for drawing oneself, not a drawing.
    if [" tips ", " consejos ", " get better at ", " mejorar en ", " practice drawing ", " practicar "].iter().any(|p| spaced.contains(p)) {
        return true;
    }
    // "what is a pie chart", "qué es un esquema": a question about the thing,
    // unless it asks how one looks ("what does the graph of 1/x look like").
    const WHAT: &[&str] = &[" what is ", " what s ", " whats ", " what are ", " que es ", " que son ", " q es ", " q son ", " k es ", " ke es ", " que significa ", " qu est ce ", " was ist ", " o que e ", " cos e ", " define ", " definition "];
    let looks = [" look like ", " looks like ", " se ve ", " aspecto ", " forma tiene "].iter().any(|p| spaced.contains(p));
    let opens_what = WHAT.iter().any(|w| spaced.starts_with(w) || spaced.starts_with(&format!(" {}", w.trim_start())));
    opens_what && !looks && !words.iter().any(|w| matches!(*w, "draw" | "show" | "make" | "dibuja" | "muestra" | "hazme" | "dessine" | "zeichne"))
}

/// Talk about a visual, not a request for one (see `about_not_asking`).
pub fn talks_about_a_visual(message: &str) -> bool {
    let plain = normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    about_not_asking(&words, &format!(" {} ", words.join(" ")))
}

pub fn asked(message: &str) -> Visual {
    let plain = normalize(message);
    let words: Vec<&str> = plain.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let spaced = format!(" {} ", words.join(" "));
    if complains_about_a_drawing(&words, &spaced) {
        return Visual::Refused;
    }
    if about_not_asking(&words, &spaced) {
        return Visual::None;
    }
    let why_not = asks_why_not(&spaced);
    // "don t" is two words once the apostrophe goes.
    let negated = |at: usize| {
        !why_not
            && words[at.saturating_sub(4)..at].iter().enumerate().any(|(i, w)| {
                NOT.contains(w) || (*w == "t" && i > 0 && matches!(words[at.saturating_sub(4) + i - 1], "don" | "didn" | "doesn"))
            })
    };
    let mut refused = false;
    let mut diagram = false;
    let mut drawing = false;
    for (at, w) in words.iter().enumerate() {
        let is_diagram = DIAGRAM.contains(w) || (*w == "plot" && plot_is_a_graph(&words, at)) || (*w == "plotea" || *w == "plotear");
        // "la de dibujos", "una peli de dibujos", "dibujos animados": a cartoon, not a drawing to
        // make ("la otra, la de dibujos" drew a concept map of Spider-Man films, round 4, 19 Nov).
        let cartoon = *w == "dibujos" && (at.checked_sub(1).is_some_and(|i| words[i] == "de") || words.get(at + 1) == Some(&"animados"));
        let is_drawing = !is_diagram && !cartoon && drawing_word(w);
        if !(is_diagram || is_drawing) {
            continue;
        }
        if negated(at) {
            refused = true;
            continue;
        }
        diagram |= is_diagram;
        drawing |= is_drawing;
    }
    if DIAGRAM_PHRASES.iter().any(|p| spaced.contains(&format!(" {p} "))) {
        diagram = true;
    }
    // "can i see both", "muéstramelo": to see, with nothing named, is to see
    // what the chat is about (it only counts with a chat before it).
    let to_see = !refused
        && words.iter().any(|w| SEE.contains(w) || LABEL.contains(w))
        && names_no_subject(message);
    if diagram {
        Visual::Diagram
    } else if drawing || to_see {
        Visual::Drawing
    } else if refused {
        Visual::Refused
    } else {
        Visual::None
    }
}

/// Asking for names on it: alone ("label it for me"), it means the drawing of
/// what the chat is about, with its parts named.
const LABEL: &[&str] = &["label", "labels", "labelled", "labeled", "etiqueta", "etiquetalo", "etiquetala", "etiquetado", "senala", "senalalo", "beschrifte", "legende", "rotula"];

/// Asking to see: alone, it means "show me it".
const SEE: &[&str] = &[
    "see", "seeing", "show", "viendolo", "viendola", "ver", "verlo", "verla", "verlos", "mostrar", "muestrame", "muestramelo", "muestramela", "ensename", "ensenamelo", "ensenamela", "voir", "montre", "montre-moi", "sehen",
    "zeig", "zeige", "mostra", "mostre", "vedere", "mostrami",
];

/// The words of a message that name something: not the ask, the person or a
/// word pointing back. "can u draw the forces" gives "forces".
pub fn named_words(message: &str) -> Vec<String> {
    normalize(message)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3 && !SAYS_NOTHING.contains(w) && !DIAGRAM.contains(w) && !drawing_word(w) && !SEE.contains(w) && w != &"plot")
        .map(str::to_string)
        .collect()
}

/// Whether everything a message names was already in the chat: "can u draw the
/// forces" after an answer about forces on a ramp is a drawing of THAT, not a
/// picture to make. Words compared by their start, so "force" finds "forces".
pub fn refers_to(message: &str, chat: &str) -> bool {
    let named = named_words(message);
    let chat = normalize(chat);
    let stem = |w: &str| w.chars().take(5).collect::<String>();
    !named.is_empty() && named.iter().all(|w| chat.split(|c: char| !c.is_alphanumeric()).any(|c| c.chars().count() >= 3 && stem(c) == stem(w)))
}

/// Words that say nothing about WHAT to show: the ask itself, the person,
/// "it", "that function", "to help me learn". A message of only these leans on
/// the chat for its subject.
const SAYS_NOTHING: &[&str] = &[
    // English
    "a", "an", "the", "some", "any", "more", "few", "it", "its", "this", "that", "these", "those", "them", "one", "ones", "me", "i", "im", "my", "we", "us", "you", "u", "ya", "your", "can", "could",
    "would", "will", "should", "please", "pls", "plz", "use", "using", "used", "make", "made", "do", "does", "did", "draw", "drew", "show", "give", "add", "put", "include", "with", "in", "into", "on",
    "as", "for", "to", "of", "about", "help", "helps", "learn", "learning", "understand", "study", "studying", "better", "see", "look", "not", "cant", "t", "no", "why", "also", "too", "again", "instead",
    "now", "so", "and", "or", "is", "are", "be", "there", "way", "maybe", "like", "just", "how", "what", "explain", "explaining", "teach", "something", "thing", "things", "stuff", "need", "want",
    "wanna", "gonna", "really", "ok", "okay", "yes", "yeah", "thanks", "thank", "pic", "pictures", "picture", "image", "images", "drawing", "drawings", "sketch", "function", "functions", "formula",
    "formulas", "equation", "equations", "example", "examples", "topic", "concept", "concepts", "process", "idea", "ideas", "answer", "above", "previous", "last", "first", "same", "other",
    "dont", "don", "isn", "aren", "possible", "able", "kind", "type", "sort", "lol", "bro", "man", "hey", "hi", "all", "everything", "each", "step", "steps", "by",
    "both", "two", "three", "get", "got", "confused", "lost", "clue", "still", "again", "instead", "maybe", "easier", "simpler", "clearer", "faster", "quick", "quickly", "here",
    "without", "seeing", "understood", "makes", "sense", "would", "much", "tmb", "tb", "tbn", "entenderia", "entendería", "comprenderia", "comprendo", "veo", "viendolo", "sin", "mas",
    "ambos", "ambas", "dos", "pillo", "pille", "entiendo", "entendi", "capto", "lio", "perdido", "perdida", "facil", "claro", "rapido", "aqui", "mejor", "asi",
    // Spanish
    "un", "una", "unos", "unas", "el", "la", "los", "las", "lo", "le", "les", "me", "te", "se", "mi", "mis", "tu", "tus", "yo", "puedes", "podrias", "puedo", "podes", "hazme", "haz", "haces",
    "hacer", "hacerme", "dame", "muestra", "muestrame", "muestralo", "ensename", "ensenar", "usa", "usar", "usando", "con", "en", "de", "del", "al", "y", "o", "tambien", "mejor", "entender",
    "aprender", "ayudarme", "ayuda", "ayudame", "ver", "verlo", "esto", "eso", "este", "esta", "estos", "esas", "esos", "mas", "algun", "alguna", "algunos", "otra", "otro", "que", "para", "por",
    "favor", "porfa", "porfi", "no", "sabes", "si", "explica", "explicame", "explicarlo", "dibujo", "dibujos", "imagen", "imagenes", "ejemplo", "ejemplos", "tema", "funcion", "funciones",
    "formula", "ecuacion", "ecuaciones", "proceso", "concepto", "anterior", "ultimo", "mismo", "todo", "paso", "pasos", "quiero", "necesito", "porque", "como", "es", "son", "ahora", "otra", "vez",
    // French, German, Portuguese, Italian: the commonest few.
    "le", "les", "des", "du", "une", "moi", "tu", "peux", "pouvez", "fais", "faire", "avec", "pour", "et", "ca", "cela", "ceci", "plus", "mich", "mir", "du", "kannst", "bitte", "mach", "mache",
    "machen", "zeig", "zeige", "mit", "fur", "und", "das", "es", "ein", "eine", "einen", "voce", "pode", "faz", "fazer", "mostra", "mostre", "com", "para", "um", "uma", "isso", "isto", "mim", "puoi",
    "fai", "fare", "mostrami", "con", "per", "questo", "uno", "mi",
];

/// True when the message names nothing to draw: every word is the ask, the
/// person, or a word that points back ("that function"). Then what to draw is
/// what the chat was about.
pub fn names_no_subject(message: &str) -> bool {
    let plain = normalize(message);
    plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .all(|w| SAYS_NOTHING.contains(&w) || DIAGRAM.contains(&w) || drawing_word(w) || SEE.contains(&w) || LABEL.contains(&w) || w == "plot" || w.chars().all(|c| c.is_ascii_digit()))
}

/// Art asked for by its look: a style, a mood, a use. A picture, made in Images.
pub fn asks_for_art(message: &str) -> bool {
    let plain = normalize(message);
    let spaced = format!(" {plain} ");
    [
        " anime ", " manga ", " cartoon ", " cute ", " kawaii ", " realistic ", " photorealistic ", " watercolor ", " watercolour ", " oil painting ", " pixel art ", " wallpaper ", " poster ",
        " portrait ", " logo ", " cyberpunk ", " fantasy ", " aesthetic ", " vibes ", " painting ", " paint ", " acuarela ", " realista ", " fondo de pantalla ", " retrato ", " cartel ", " bonito ",
        " bonita ", " mono ", " mona ", " dibujos animados ", " estilo ", " style ", " photo ", " foto ", " avatar ", " meme ", " sticker ", " tattoo ", " tatuaje ",
    ]
    .iter()
    .any(|p| spaced.contains(p))
}

#[cfg(test)]
mod hobby_is_not_an_ask {
    #[test]
    fn liking_to_draw_asks_for_no_picture() {
        assert!(super::talks_about_a_visual("me llamo Irene, tengo 15 años y me gusta el voley y dibujar"));
        assert!(super::talks_about_a_visual("I'm 16, I like drawing and football"));
        assert!(!super::talks_about_a_visual("draw me a dog playing football"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagram_a_drawing_or_none() {
        for m in [
            "can u use graphs to help me learn",
            "can u not make diagrams?",
            "make me a concept map of the french revolution",
            "hazme un esquema de la célula",
            "show me visually how it works",
            "plot y = x^2",
            "fais-moi un schéma du cœur",
            "zeichne ein Diagramm vom Wasserkreislauf",
            "dibuja la gráfica de la función",
            "why can't you draw graphs",
        ] {
            assert_eq!(asked(m), Visual::Diagram, "{m}");
        }
        for m in ["draw it", "dibújamelo", "a picture of the heart please", "can you draw a castle"] {
            assert_eq!(asked(m), Visual::Drawing, "{m}");
        }
        // A cartoon, not a drawing to make (round 4, 19 Nov); "hazme unos dibujos" still is one.
        assert_eq!(super::asked("la otra, la de dibujos"), super::Visual::None);
        assert_eq!(super::asked("una peli de dibujos animados para niños"), super::Visual::None);
        assert_eq!(super::asked("hazme unos dibujos de la célula"), super::Visual::Drawing);
        for m in ["pls dont draw anything just explain how vaccines work", "no diagrams, just tell me", "explícamelo sin dibujos", "without a graph please, words only"] {
            assert_eq!(asked(m), Visual::Refused, "{m}");
        }
        for m in ["what is the plot of the great gatsby", "explain photosynthesis", "thanks that helped", "what does sketchy mean"] {
            assert!(matches!(asked(m), Visual::None | Visual::Drawing), "{m}: {:?}", asked(m));
        }
        assert_eq!(asked("what is the plot of the great gatsby"), Visual::None);
        // A question with the drawing asked for beside it.
        for m in ["how do tides work? add a drawing", "why is the sky blue, with a diagram please", "¿por qué se mueven las placas? con un dibujo"] {
            assert!(matches!(asked(m), Visual::Drawing | Visual::Diagram), "{m}: {:?}", asked(m));
        }
        for m in ["should i add a diagram to my lab report?", "what is a drawing tablet", "who painted the picture with a smile"] {
            assert!(matches!(asked(m), Visual::None), "{m}: {:?}", asked(m));
        }
    }

    #[test]
    fn a_message_that_leans_on_the_chat() {
        for m in ["can u use graphs to help me learn", "can u not make diagrams?", "draw it", "show me that function in a graph", "hazme un esquema de eso", "can you make a diagram for this pls", "dibújamelo porfa"] {
            assert!(names_no_subject(m), "{m}");
        }
        for m in ["draw the heart", "make a diagram of the water cycle", "graph y = x^2", "esquema de la revolución francesa", "draw a cat"] {
            assert!(!names_no_subject(m), "{m}");
        }
        assert_eq!(asked("can i see both"), Visual::Drawing);
        assert_eq!(asked("label it for me"), Visual::Drawing);
        for m in ["con un dibujo lo entendería mejor", "dibújalo tmb", "i dont get it without seeing it"] {
            assert!(matches!(asked(m), Visual::Drawing | Visual::Diagram), "{m}: {:?}", asked(m));
            assert!(names_no_subject(m), "{m}");
        }
        assert_eq!(asked("histogram of these scores: 45 52 58 61 63"), Visual::Diagram);
        assert_eq!(asked("timeline of the cold war, main events"), Visual::Diagram);
        assert_eq!(asked("hazme una línea del tiempo de la edad media"), Visual::Diagram);
        for m in ["in stats whats the difference between a histogram and a scatter plot", "how do i make a pie chart in excel", "omg thx the graph was perfect", "q es un diagrama de flujo", "we need to chart a new course for the club", "what is a pie chart", "what's a flowchart used for", "graph theory basics", "thanks that diagram helped", "gracias, el esquema me ha venido genial", "explain this diagram i made", "should i buy graph paper"] {
            assert_eq!(asked(m), Visual::None, "{m}");
        }
        assert_eq!(asked("what does the graph of 1/x look like"), Visual::Diagram);
        for m in ["is there a diagram of the krebs cycle?", "do you have a diagram of the heart", "hay algún esquema del ciclo de calvin?", "why cant you make graphs?"] {
            assert_eq!(asked(m), Visual::Diagram, "{m}");
        }
        for m in ["who invented the bar chart", "should i use a line graph or a scatter plot for my lab", "q grafico uso para porcentajes", "any tips for drawing faces"] {
            assert!(matches!(asked(m), Visual::None), "{m}: {:?}", asked(m));
        }
        assert_eq!(asked("muéstramelo"), Visual::Drawing);
        assert_eq!(asked("show me how to solve it"), Visual::None);
        let chat = "A block on a ramp has three forces acting on it: gravity, the normal force and friction.";
        assert!(refers_to("can u draw the forces", chat));
        assert!(!refers_to("can u draw a cat", chat));
        assert!(!refers_to("draw it", chat));
    }
}
