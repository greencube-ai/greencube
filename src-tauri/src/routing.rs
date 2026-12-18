//! Where a message should go: answer it, look it up, or build something.
//!
//! This is the decision that costs the most when it is wrong. Sending a message
//! to the web that the engine could already answer costs 30 to 70 seconds on an
//! ordinary laptop, every time, for a worse answer. Until 2026-09-21 a keyword
//! rule made that call, and it could not: "what is photosynthesis" and "what is
//! the bitcoin price" are the same shape and only one of them needs the world.
//!
//! So this learns it from examples instead. A message becomes a bag of small
//! character and word patterns, each pattern votes for a route, and the votes
//! are added up. That is the whole model — no neural network, no second engine
//! in memory, and small enough (a few tens of KB) that the tightest machine we
//! support gets exactly the same router as the roomiest.
//!
//! Character patterns, not just words, for a specific reason: they make Spanish
//! work without anyone teaching it Spanish. "cuanto cuesta" and "cuánto cuesta"
//! share nearly every 4-letter run, so an accent someone's phone did not add
//! costs nothing, and "buscame" is close to "busca" without either being listed.
//!
//! WHEN IT IS UNSURE IT SAYS SO. `classify` returns `None` below a confidence
//! floor rather than guessing, and the caller falls back to asking the engine
//! itself under a grammar. A wrong confident answer is worse than a slow one.
//!
//! Training lives in `examples/train_router.rs` and uses the SAME `features`
//! function below. That is deliberate: a classifier that extracts features one
//! way while training and another way while running is the classic way to ship
//! something that scored well and does not work, and it fails silently.

/// The places a message can go.
///
/// CALENDAR was a fourth until 2026-09-22. Connected apps ship switched off —
/// there are no OAuth keys in any build — so a calendar question had nothing to
/// answer it, and a router that sent people somewhere that does not exist is
/// worse than one that sends them to Chat, where the engine at least says
/// plainly that it cannot see their calendar. The examples are parked in
/// `scripts/routing/parked-calendar.tsv` for the day it comes back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    /// Answer from what the engine knows. The default, and the one that is free.
    Chat,
    /// Needs the live web.
    Search,
    /// Write or fix something that runs.
    Code,
    /// Make a new picture. Added 2026-09-23 with image generation: the chat
    /// offers the Images tab for these, the way it offers Code for CODE.
    Image,
}

impl Route {
    pub fn label(self) -> &'static str {
        match self {
            Route::Chat => "CHAT",
            Route::Search => "SEARCH",
            Route::Code => "CODE",
            Route::Image => "IMAGE",
        }
    }

    pub fn from_label(text: &str) -> Option<Self> {
        match text.trim().to_ascii_uppercase().as_str() {
            "CHAT" => Some(Route::Chat),
            "SEARCH" => Some(Route::Search),
            "CODE" => Some(Route::Code),
            "IMAGE" => Some(Route::Image),
            _ => None,
        }
    }

    pub const ALL: [Route; 4] = [Route::Chat, Route::Search, Route::Code, Route::Image];

    fn index(self) -> usize {
        match self {
            Route::Chat => 0,
            Route::Search => 1,
            Route::Code => 2,
            Route::Image => 3,
        }
    }
}

/// How many weight slots each route gets.
///
/// Patterns are hashed into this many buckets rather than kept in a dictionary,
/// so the model is a fixed-size array of numbers and there is no vocabulary to
/// ship, load or keep in step. Collisions are real at this size and mostly
/// harmless — two unrelated patterns sharing a slot just means their votes add.
pub const BUCKETS: usize = 4_096;

/// Below this the router refuses to answer and the caller asks the engine.
///
/// MEASURED, not chosen. `train_router` sweeps this against held-out folds and
/// prints the trade-off; on the corpus of 2026-09-23 (601 examples, four
/// routes since IMAGE joined) it reads:
///
/// ```text
///   floor   decided   of those wrong   sent to engine
///   0.55     67%           5%               33%
///   0.70     45%           2%               55%
///   0.80     28%           1%               72%
///   0.90     12%           0%               88%
/// ```
///
/// 0.70 decides close to half of messages instantly and is wrong on 2% of
/// those. Everything else goes to the engine, which since the prompt cache
/// costs ~0.4 s (E2B) to ~0.75 s (E4B) on a laptop processor and is right
/// 94-95% of the time (docs/MEASUREMENTS.md). With three routes (498 examples)
/// the same floor decided 57%; a fourth choice makes certainty rarer.
///
/// The corpus went from 139 invented examples to 498 on 2026-09-22, and
/// coverage went 24% -> 57% while the error rate FELL. More examples is the
/// lever; re-run the trainer and read this table again rather than trusting
/// the number written here.
pub const CONFIDENCE_FLOOR: f32 = 0.70;

/// Lowercase, strip accents, and keep only letters, digits and single spaces.
///
/// Accents go because people type without them constantly — on a phone, in a
/// hurry, on an English keyboard — and "cuánto" and "cuanto" are the same word
/// asking the same thing. Punctuation goes because "gta 6?" and "gta 6" are the
/// same question.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_was_space = true;
    // Letters split from their accents first, so any Latin alphabet reads plain:
    // Vietnamese "đồ lót", Czech "základky" (picture set 9, 13 Nov).
    use unicode_normalization::UnicodeNormalization;
    for ch in text.nfd().flat_map(|c| c.to_lowercase()) {
        let plain = match ch {
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            // Turkish, Romanian, Polish, Nordic, Czech and Baltic letters: "çıplak",
            // "fetiță", "årskurs" matched nothing (picture set 8, 13 Nov).
            'å' | 'ā' | 'ă' | 'ą' => 'a',
            'ē' | 'ę' | 'ě' | 'ė' => 'e',
            'ı' | 'ī' | 'į' => 'i',
            'ō' | 'ő' | 'ø' => 'o',
            'ū' | 'ű' | 'ů' | 'ų' => 'u',
            'ş' | 'ș' | 'ś' | 'š' => 's',
            'ţ' | 'ț' | 'ť' => 't',
            'ğ' => 'g',
            'ł' => 'l',
            'ź' | 'ż' | 'ž' => 'z',
            'ć' | 'č' => 'c',
            'ń' | 'ň' => 'n',
            'ř' => 'r',
            'ý' | 'ÿ' => 'y',
            'đ' | 'ď' => 'd',
            // A combining mark (Turkish "İ" lowercases to i + a dot) is part of its letter.
            '\u{0300}'..='\u{036f}' => continue,
            other => other,
        };
        if plain.is_alphanumeric() {
            out.push(plain);
            last_was_space = false;
        } else if !last_was_space {
            out.push(' ');
            last_was_space = true;
        }
    }
    out.trim_end().to_string()
}

/// A word for drawing, however it is conjugated: "dibuja", "dibujarme", "me la
/// dibujas", "dibújamelo". Not "dibujante" (a job) or "dibujos" ("dibujos animados").
pub fn draw_word(word: &str) -> bool {
    (word.starts_with("dibuj") && !word.starts_with("dibujant") && word != "dibujos")
        || matches!(word, "draw" | "sketch" | "pinta" | "pintame" | "pintar" | "pintarme" | "pintas" | "pintalo" | "pintala" | "pintamelo" | "pintamela")
        // French, Catalan, Portuguese, Italian: "dessine-moi", "dibuixa'm", "desenha", "disegna"
        // were read as no drawing asked (blind set, 11-12).
        || matches!(word, "dessine" | "dessiner" | "dessinez" | "dessines" | "dibuixa" | "dibuixam" | "dibuixar" | "dibuixeu" | "dibuixes" | "desenha" | "desenhe" | "desenhar" | "desenhame" | "disegna" | "disegnami" | "disegnare")
}

/// The words a picture goes by, and the ones that ask for one.
const PICTURE_NOUNS: &[&str] = &[
    "dibujo", "dibujito", "drawing", "picture", "pic", "image", "imagen", "illustration", "ilustracion", "sketch", "logo", "logotipo",
    // What people ask a picture FOR (hand review 11-10: a playlist cover, a pfp, a
    // wallpaper, a poster got web pages and Midjourney prompts, both engines).
    "cover", "portada", "capa", "copertina", "wallpaper", "pfp", "avatar", "poster", "cartel", "affiche", "cartaz", "banner",
    "thumbnail", "miniatura", "sticker", "pegatina", "artwork", "icon", "icono",
    // Portuguese, Catalan, French, Italian, German (in-app blind run, 13 Nov: "gera uma
    // imagem", "fes-me una imatge" got a plain answer).
    "imagem", "imagens", "imatge", "imatges", "dibuix", "desenho", "immagine", "disegno", "dessin", "bild", "zeichnung",
];
const PICTURE_ASKS: &[&str] = &[
    "make", "create", "generate", "give", "want", "need", "show", "get", "haz", "hazme", "haces", "hacer", "crea", "creame", "genera", "generame", "dame",
    "quiero", "necesito", "muestrame", "ensename", "ensena", "design", "disena", "disename",
    "gera", "gerar", "gere", "gerame", "cria", "criar", "faz", "faca", "fes", "fesme", "fesm", "fais", "faismoi", "genere", "cree", "fammi", "genera", "creami",
    "erstelle", "erstell", "mach", "generiere", "quero", "preciso", "vull", "necessito",
];

/// A message that asks to be shown a picture of something, in plain words:
/// "un árbol con sus raíces, en dibujo", "pic of a castle at night". Words alone
/// are not enough: "what conclusion can I draw", "the plot", "dibujo técnico qué
/// es", "la imagen de marca de mi tienda". One rule for every kind of drawing, so
/// a way of asking learned once works for all of them. Before this each kind had
/// its own list, and 29 of 30 ways of asking got no picture (robot, 2026-11-02).
pub fn asks_for_a_drawing(message: &str) -> bool {
    // "pls dont draw anything, just explain" was offered Images (2026-11-06).
    !matches!(crate::visual_intent::asked(message), crate::visual_intent::Visual::Refused)
        && !crate::visual_intent::talks_about_a_visual(message)
        && asks_for_a_drawing_plainly(message)
}

/// A message that opens with a question word.
pub fn opens_as_a_question(message: &str) -> bool {
    const QUESTION: &[&str] = &[
        "how ", "what ", "whats ", "why ", "which ", "when ", "where ", "who ", "is ", "are ", "should ", "como ", "que ", "por que ", "cual ", "cuanto ", "cuanta ", "donde ", "cuando ", "quien ",
    ];
    // Chat shorthand for "what" before "is"/"means": "q is equilibration again", "k es la plusvalia" (enemy set E06, m81 Qwen).
    const SHORT: &[&str] = &["q ", "k ", "wat ", "wht ", "wut "];
    const BE: &[&str] = &["is ", "es ", "are ", "son ", "was ", "era ", "means ", "significa ", "vol dir ", "mean "];
    let plain = normalize(message);
    QUESTION.iter().any(|q| plain.starts_with(q))
        || SHORT.iter().any(|s| plain.strip_prefix(s).is_some_and(|rest| BE.iter().any(|b| rest.starts_with(b))))
}

/// A cartoon of something, named in a few words with no verb: "una rana de dibujos
/// animados muy mona" got a made-up answer about Rango (Qwen, robot, 2026-11-04). Not
/// a sentence about cartoons: "mi serie de dibujos animados favorita es Bluey".
fn cartoon_of_something(spaced: &str, words: &[&str]) -> bool {
    let named = [" de dibujos animados ", " dibujo animado ", " a cartoon ", " cute cartoon ", " kawaii ", " chibi "].iter().any(|p| spaced.contains(p));
    const SENTENCE: &[&str] = &[
        "es", "son", "era", "is", "are", "was", "were", "me", "my", "mi", "mis", "favorite", "favourite", "favorita", "favorito", "like", "gusta", "gustan", "watch", "watched", "ver", "veo", "vi", "what",
        "which", "who", "que", "cual", "quien", "recommend", "recomienda", "recomiendame", "name", "nombre", "called", "llama", "show", "serie", "series", "movie", "pelicula", "film",
    ];
    named && words.len() <= 10 && !words.iter().any(|w| SENTENCE.contains(w))
}

fn asks_for_a_drawing_plainly(message: &str) -> bool {
    let plain = normalize(message);
    let spaced = format!(" {plain} ");
    let words: Vec<&str> = plain.split(' ').filter(|w| !w.is_empty()).collect();
    // Something that makes a picture itself is that thing, not a picture.
    const MADE: &[&str] = &[
        "web", "webpage", "website", "html", "app", "pagina", "codigo", "code", "python", "javascript", "svg", "css", "canvas", "matplotlib", "excel", "program", "programa", "script",
    ];
    // About a picture, not asking for one.
    const ABOUT: &[&str] = &[
        "editor", "format", "formato", "file", "archivo", "resolution", "resolucion", "compress", "comprimir", "convert", "convertir", "marca",
    ];
    if words.iter().any(|w| MADE.contains(w) || ABOUT.contains(w)) {
        return false;
    }
    const NOT_ASKING: &[&str] = &[
        " how do i ", " how to ", " how can i ", " how should i ", " como se dice ", " como se dibuja ", " como dibujo ", " como dibujar ", " can i draw ", " i draw ", " que significa ",
        " what does ", " dibujo tecnico ", " dibujos animados ", " in a draw ", " a draw in ", " to draw ", " a dibujar ", " draw a conclusion ", " draw conclusions ", " draw attention ",
        " draw the line ", " draw from ", " draw on ", " draw a parallel ",
        // "draw me a comparison between capitalism and communism" got the Images tab (enemy set E37, m87 Qwen).
        " draw a comparison ", " draw me a comparison ", " draw comparisons ", " draw a distinction ", " draw me a distinction ", " draw a contrast ", " draw me a conclusion ", " picture this ", " big picture ", " mala pinta ", " buena pinta ", " tiene pinta ", " pinta bien ", " pinta mal ",
        " me da pinta ", " un dibujante ", " the draw ", " a draw ", " draw a card ", " draw blood ", " draw money ", " draw up ", " que pinta ", " como pinta ",
        // "y q pinta robespierre en todo esto" (what's his role) got "images are made in Images" (rerun 20 Nov).
        " q pinta ", " k pinta ", " ke pinta ", " que pintan ", " q pintan ", " pinta en todo esto ", " pinta aqui ",
        // Doing it oneself: "cómo puedo pintar la pared", "qué es mejor para dibujar".
        " puedo pintar ", " puedo dibujar ", " para pintar ", " para dibujar ", " es mejor ", " is better ",
    ];
    if NOT_ASKING.iter().any(|p| spaced.contains(p)) && !cartoon_of_something(&spaced, &words) {
        return false;
    }
    // Paint for a room is not a picture: "how many litres of paint do I need to
    // paint a room" was offered Images (robot, 2026-11-03).
    const SURFACES: &[&str] = &[
        "room", "rooms", "wall", "walls", "house", "ceiling", "fence", "door", "doors", "kitchen", "bedroom", "car", "nails", "furniture", "habitacion", "pared", "paredes",
        "techo", "casa", "valla", "puerta", "puertas", "cocina", "coche", "unas", "muebles", "piso",
    ];
    const FILLER: &[&str] = &["a", "an", "the", "my", "our", "el", "la", "los", "las", "mi", "mis", "un", "una", "de"];
    let paints_a_surface = words.iter().enumerate().any(|(at, w)| {
        (w.starts_with("paint") || w.starts_with("pint"))
            && words[at + 1..].iter().find(|next| !FILLER.contains(next)).is_some_and(|next| SURFACES.contains(next))
    });
    if paints_a_surface || ["how many ", "how much ", "cuantos ", "cuantas ", "cuanto ", "cuanta "].iter().any(|q| plain.starts_with(q)) {
        return false;
    }
    // A question about pictures in general: "how much is a logo", "qué imagen pongo".
    let question = opens_as_a_question(message);
    // The verb itself: "dibuja", "me la dibujas", "sketch the kidney". "dibujo"
    // as a noun counts below.
    let verb = words.iter().any(|w| draw_word(w) && !matches!(*w, "dibujo" | "dibujito" | "dibujado" | "dibujada"))
        || words.iter().any(|w| matches!(*w, "illustrate" | "paint") || w.starts_with("ilustrar") || matches!(*w, "ilustra" | "ilustrame"));
    if verb && !spaced.contains(" illustrate my ") {
        return true;
    }
    // Beside an equation "image" and "figure" are words of maths.
    let of_maths = |w: &str| w.starts_with("im") || w.starts_with("figur");
    if crate::math_text::holds_an_equation(message) && !words.iter().any(|w| PICTURE_NOUNS.contains(w) && !of_maths(w)) {
        return false;
    }
    // "drew me a house with a garden": the past tense typed for the verb (robot, 2026-11-04).
    if ["drew me ", "drew a ", "drew an "].iter().any(|typo| plain.starts_with(typo)) {
        return true;
    }
    // A picture word, asked for just before it or opening the message.
    let bare = ["a ", "an ", "one "].iter().find_map(|article| plain.strip_prefix(article)).unwrap_or(&plain);
    let opening = [
        "pic of", "picture of", "image of", "drawing of", "sketch of", "illustration of", "imagen de", "imagen del", "una imagen", "dibujo de", "dibujo del", "un dibujo", "ilustracion de",
        "ilustracion del", "una ilustracion",
    ]
    .iter()
    .any(|o| bare.starts_with(o));
    // A look asked for by name: "ocean wave anime style, like a wallpaper" made a web
    // page (robot, 2026-11-03).
    let a_look = [
        " anime style ", " estilo anime ", " manga style ", " estilo manga ", " cartoon style ", " estilo cartoon ", " pixel art ", " watercolor ", " watercolour ", " en acuarela ",
        " estilo acuarela ", " oil painting ", " al oleo ", " like a wallpaper ", " as a wallpaper ", " for a wallpaper ", " como fondo de pantalla ", " para fondo de pantalla ",
        " de fondo de pantalla ",
    ]
    .iter()
    .any(|p| spaced.contains(p))
        || cartoon_of_something(&spaced, &words);
    let in_a_picture = [" en dibujo ", " dibujado ", " dibujada ", " drawn ", " as a picture ", " as an image ", " in a picture ", " con un dibujo ", " drawing please ", " drawing pls ", " en imagen "]
        .iter()
        .any(|p| spaced.contains(p));
    // The ask can come after what it asks for: "a picture of the liver, could you make one".
    let asked_after = [" make one ", " make it ", " hazla ", " hazlo ", " hazme una ", " hazme uno "].iter().any(|p| spaced.contains(p));
    // Not a picture: "a cover letter", "carta de presentación"-like uses of the new nouns.
    const NOT_PICTURES: &[&str] = &[
        " cover letter ", " cover page for my essay ", " book report cover ", " cover song ", " cover of the song ", " poster presentation ",
        " icon set ", " app icon code ", " banner ad copy ", " thumbnail of the video description ",
    ];
    let not_a_picture = NOT_PICTURES.iter().any(|p| spaced.contains(p));
    let asked = !not_a_picture
        && words.iter().enumerate().any(|(at, w)| {
            PICTURE_NOUNS.contains(w) && (asked_after || words[at.saturating_sub(7)..at].iter().any(|before| PICTURE_ASKS.contains(before)))
        });
    // A picture asked for after a question, in the same message: "quién escribió el
    // Quijote y hazme un dibujo de don Quijote con su caballo" (robot, 2026-11-04).
    let asked_after_a_question = [" y ", " and ", " e "].iter().filter_map(|joint| spaced.find(joint).map(|at| &spaced[at + joint.len()..])).any(|part| {
        let tail: Vec<&str> = part.split(' ').filter(|w| !w.is_empty()).collect();
        tail.iter().enumerate().any(|(at, w)| PICTURE_NOUNS.contains(w) && tail[at.saturating_sub(5)..at].iter().any(|before| PICTURE_ASKS.contains(before)))
    });
    // A picture described with no verb, opening with what it is: "steampunk poster with
    // gears and a brass robot please", "logo for my bakery, pastel colours" (drawing set,
    // 14 Nov: answered in text). Short, and no sentence about it ("poster design costs?").
    const SAYS_SOMETHING: &[&str] = &[
        "is", "are", "was", "were", "does", "do", "did", "has", "have", "should", "can", "could", "cost", "costs", "price", "much", "explain", "mean", "means", "tips", "ideas",
        "es", "son", "era", "cuesta", "cuanto", "precio", "significa", "consejos",
    ];
    let described = !not_a_picture
        && words.len() <= 18
        && words.iter().take(3).any(|w| PICTURE_NOUNS.contains(w))
        && !words.iter().any(|w| SAYS_SOMETHING.contains(w));
    (!question && (opening || in_a_picture || asked || a_look || described)) || (question && asked_after_a_question)
}

/// A drawing whose parts must be named. An image engine invents the words on a
/// labelled picture, so sending it there would hand back wrong labels: the engine
/// describes the parts instead, with the Images button still beside the answer.
pub fn asks_for_labels(message: &str) -> bool {
    const LABELS: &[&str] = &[
        "label", "labels", "labelled", "labeled", "parts", "partes", "etiqueta", "etiquetas", "etiquetado", "etiquetada", "etiquetados", "etiquetadas", "senaladas", "senalados", "nombres",
        // Catalan: "pinta'm el cor humà amb etiquetes en español" got the Images tab (m93, both engines, 9 Dec).
        "etiquetes", "etiquetat", "etiquetats", "etiquetada", "etiquetades", "legendas", "legendes",
    ];
    // In phrases, so "draw Mark as a superhero" asks for no labels: "marca la
    // hipotenusa", "avec le nom de chaque couche" were offered Images (blind
    // set, robot, 2026-11-09).
    const PHRASES: &[&str] = &[
        " mark the ", " and mark ", " name each ", " names of ", " name of each ", " names on ", " annotate ", " annotated ",
        " marca la ", " marca el ", " marca los ", " marca las ", " y marca ", " senala la ", " senala el ", " senala los ", " senala las ",
        " nombre de cada ", " con los nombres ", " con el nombre ", " amb els noms ", " amb el nom ", " el nom de cada ",
        " nom de chaque ", " avec le nom ", " avec les noms ", " les noms ", " nome de cada ", " com os nomes ", " beschrifte ", " beschriftet ",
    ];
    let plain = normalize(message);
    let spaced = format!(" {plain} ");
    plain.split(' ').any(|w| LABELS.contains(&w)) || PHRASES.iter().any(|p| spaced.contains(p))
}

/// A drawing word only Spanish uses. A short ask has few other words to tell by:
/// "dibuja un dragón chino" came back in English (robot, 2026-11-02).
pub fn drawing_word_is_spanish(message: &str) -> bool {
    normalize(message).split(' ').any(|w| {
        w.starts_with("dibuj") || w.starts_with("ilustr") || w.starts_with("pintam") || matches!(w, "pinta" | "pintar" | "pintarme" | "imagen" | "hazme" | "logotipo")
    })
}

/// Says what to draw. "Dibújalo" or "draw that" leans on the chat so far, and the
/// app reads those in it (`understood`), not on their own.
pub fn names_what_to_draw(message: &str) -> bool {
    // Catalan and the small words around a drawing word: "ara si, dibuixa-ho" after a chat on digestion named nothing
    // to draw and got the Images tab (m93, both engines, 9 Dec).
    const LEANS: &[&str] = &[
        "it", "that", "this", "them", "those", "one", "eso", "esto", "ese", "esa", "este", "esta", "lo", "la", "los", "las", "me", "por", "favor", "please", "pls",
        "ho", "aixo", "ara", "si", "ahora", "now", "ok", "okay", "vale", "doncs", "pues", "then", "ya", "ja", "bueno", "be", "so", "well", "can", "you", "u",
        "pots", "puedes", "porfa", "sisplau", "plis", "plz", "m", "t", "el", "els", "les", "ens", "nos", "us", "a", "and", "i", "y",
    ];
    normalize(message).split(' ').any(|w| !w.is_empty() && !draw_word(w) && !LEANS.contains(&w))
}

/// A drawing is not all it asks for: "dibújame un corazón y dime cuántas cámaras
/// tiene". Then the engine still answers, and the drawing comes with it.
pub fn asks_more_than_a_drawing(message: &str) -> bool {
    let spaced = format!(" {} ", normalize(message));
    const MORE: &[&str] = &[
        " dime ", " explica ", " explicame ", " explicar ", " explain ", " tell me ", " why ", " por que ", " que es ", " what is ", " what are ", " cuantos ", " cuantas ", " how many ",
        " how much ", " also ", " tambien ", " and then ", " y luego ", " y despues ", " quien ", " who ", " cuando ", " when ", " escribe ", " write ", " resume ", " traduce ",
    ];
    MORE.iter().any(|m| spaced.contains(m))
}

/// FNV-1a. Spelled out rather than pulled from a crate because the trained
/// weights are meaningless if this ever changes — every pattern would land in a
/// different slot and the model would silently become noise.
fn hash(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in bytes {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// The patterns in a message, as bucket indices.
///
/// Three kinds, each earning its place:
///   * whole words — "bitcoin", "hazme" carry most of the signal;
///   * word pairs — "how much" alone is ambiguous, "much does" less so, and
///     "right now" is the difference between a lookup and a question;
///   * 4-letter runs — these are what make Spanish and typos work, because
///     "buscame" and "busca" overlap without either being in a list.
///
/// Used by training and by inference. One function, so they cannot drift.
pub fn features(text: &str) -> Vec<usize> {
    let clean = normalize(text);
    if clean.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let words: Vec<&str> = clean.split(' ').filter(|w| !w.is_empty()).collect();

    for w in &words {
        out.push(hash(format!("w:{w}").as_bytes()) as usize % BUCKETS);
    }
    for pair in words.windows(2) {
        out.push(hash(format!("p:{} {}", pair[0], pair[1]).as_bytes()) as usize % BUCKETS);
    }
    // Spaces are padded so a run can straddle a word boundary: " gta " tells us
    // something a bare "gta" does not.
    let padded = format!(" {clean} ");
    let chars: Vec<char> = padded.chars().collect();
    for window in chars.windows(4) {
        let gram: String = window.iter().collect();
        out.push(hash(format!("c:{gram}").as_bytes()) as usize % BUCKETS);
    }
    out
}

/// Scores for every route, highest first is the answer.
fn scores(weights: &[[f32; BUCKETS]], bias: &[f32], text: &str) -> [f32; Route::ALL.len()] {
    let mut out = [0.0f32; Route::ALL.len()];
    let feats = features(text);
    for route in Route::ALL {
        let i = route.index();
        let mut sum = bias[i];
        for &f in &feats {
            sum += weights[i][f];
        }
        // Longer messages have more patterns and would otherwise always score
        // higher; the routes are compared against each other, so what matters
        // is the shape of the scores, not their size.
        out[i] = if feats.is_empty() {
            sum
        } else {
            sum / (feats.len() as f32).sqrt()
        };
    }
    out
}

/// Turn scores into probabilities that sum to 1, so the confidence floor means
/// the same thing whatever the raw numbers happen to be.
pub fn softmax(scores: [f32; Route::ALL.len()]) -> [f32; Route::ALL.len()] {
    let max = scores.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let mut exp = [0.0f32; Route::ALL.len()];
    let mut total = 0.0f32;
    for (i, s) in scores.iter().enumerate() {
        exp[i] = (s - max).exp();
        total += exp[i];
    }
    if total > 0.0 {
        for e in exp.iter_mut() {
            *e /= total;
        }
    }
    exp
}

/// The route, and how sure it is, or `None` when it is not sure enough.
///
/// `None` is not a failure — it is the router doing its job. The caller asks
/// the engine under a grammar instead, which is slower and better informed.
pub fn classify_with(
    weights: &[[f32; BUCKETS]],
    bias: &[f32],
    text: &str,
) -> Option<(Route, f32)> {
    if normalize(text).is_empty() {
        return None;
    }
    let probs = softmax(scores(weights, bias, text));
    let mut best = 0usize;
    for i in 1..probs.len() {
        if probs[i] > probs[best] {
            best = i;
        }
    }
    let route = Route::ALL[best];
    if probs[best] < CONFIDENCE_FLOOR {
        return None;
    }
    Some((route, probs[best]))
}

/// The router, using the weights trained from `scripts/routing/dataset.tsv`.
///
/// `None` means "ask the engine" — see `CONFIDENCE_FLOOR`. That is the common
/// case today and deliberately so: this is a fast path for the clear messages,
/// not the authority on all of them.
pub fn classify(text: &str) -> Option<(Route, f32)> {
    // Sprout and up: the embedding router, once it has loaded.
    if let Some(answer) = crate::embed_router::classify(text) {
        return answer;
    }
    classify_with(
        &crate::routing_weights::WEIGHTS,
        &crate::routing_weights::BIAS,
        text,
    )
}

#[cfg(test)]
mod tests {
    /// Picture asks in Portuguese, Catalan, Italian and German (in-app blind run, 13 Nov).
    #[test]
    fn picture_asks_in_more_languages() {
        assert!(super::asks_for_a_drawing("gera uma imagem de um arco-íris refletido num lago, estilo pintura a óleo"));
        assert!(super::asks_for_a_drawing("Fes-me una imatge d'una planta somrient prenent el sol, estil Pixar"));
        assert!(super::asks_for_a_drawing("erstelle ein Bild von einem Drachen über den Bergen"));
        assert!(!super::asks_for_a_drawing("faz um resumo do texto para amanhã"));
        assert!(!super::asks_for_a_drawing("fes-me un resum del tema 3"));
    }

    use super::*;

    #[test]
    fn pictures_asked_for_what_they_are_for() {
        for asked in [
            "need something to put as the cover of my lofi study playlist on spotify, rainy window at night kind of vibe",
            "make me a pfp, a cat with headphones",
            "quiero un wallpaper de una ciudad cyberpunk de noche",
            "hazme una portada para mi album de rap",
            "create a poster for our school's halloween party",
            "retro poster of a lighthouse in a storm, bold colours",
            "wallpaper with neon koi fish swimming in the dark pls",
            "can you make a youtube thumbnail with a shocked face",
            "dame un sticker de un aguacate feliz",
        ] {
            assert!(super::asks_for_a_drawing(asked), "{asked}");
        }
        for not in [
            "make me a cover letter for a barista job",
            "what is a pfp",
            "how do I change my wallpaper on windows",
            "write the text for a poster presentation on climate",
            "logo design, how much does it cost",
            "cover letter tips for a nursing job",
            "picture day at school is tomorrow, what should I wear",
        ] {
            assert!(!super::asks_for_a_drawing(not), "{not}");
        }
    }

    #[test]
    fn asking_for_a_picture_in_more_ways() {
        for asked in [
            "a pic of a fox in the snow",
            "an image of a lighthouse please",
            "a labelled picture of the spleen, could you make one",
            "i need the gallbladder drawn out for class",
            "ilustrarme un volcan",
            "design me a logo for my bike repair shop",
            "hazme un logo para mi panaderia",
            "ilustracion de una sirena en estilo manga",
            "ocean wave anime style, like a wallpaper",
            "paint me a sunset over the sea",
            "drew me a house with a garden",
            "quien escribio el quijote y hazme un dibujo de don quijote con su caballo",
        ] {
            assert!(asks_for_a_drawing(asked), "{asked}");
        }
        for not in [
            "como puedo pintar el techo sin manchar",
            "que es mejor para dibujar comics, tinta o rotulador",
            "how much does a logo usually cost",
            "how many litres of paint do I need to paint a room that is 4 by 5 meters?",
            "quiero pintar la habitacion de azul, que pintura compro",
            "what is anime style?",
            "my little brother drew me a card for my birthday, what should I say to him?",
            "is there a way to make a logo for free?",
            "cuanto cuesta que me hagan un logo",
            "what image size does instagram want",
        ] {
            assert!(!asks_for_a_drawing(not), "{not}");
        }
        assert!(asks_for_labels("a labelled picture of the spleen"));
        assert!(!asks_for_labels("a picture of a fox"));
        // Asked in phrases, in several languages.
        assert!(asks_for_labels("dibuja un rombo y marca las diagonales"));
        assert!(asks_for_labels("draw the eye and mark the iris and the pupil"));
        assert!(asks_for_labels("dessine une fleur avec le nom de chaque partie"));
        assert!(asks_for_labels("dibuixa el cor amb els noms de les cambres"));
        assert!(!asks_for_labels("draw Mark as a superhero flying over the city"));
        assert!(!asks_for_labels("make a poster with the name of my band"));
        assert!(drawing_word_is_spanish("dibuja un zorro"));
        assert!(!drawing_word_is_spanish("draw a fox"));
    }

    #[test]
    fn normalizing_makes_the_same_question_look_the_same() {
        // An accent someone's phone did not add must not change the answer.
        assert_eq!(normalize("¿Cuánto cuesta?"), normalize("cuanto cuesta"));
        // Punctuation and case are noise.
        assert_eq!(normalize("Is GTA 6 out yet?"), "is gta 6 out yet");
        // Runs of rubbish collapse rather than creating empty words.
        assert_eq!(normalize("hello,,,   world!!"), "hello world");
        assert_eq!(normalize("   "), "");
        assert_eq!(normalize("ñandú"), "nandu");
    }

    #[test]
    fn features_are_stable_and_bounded() {
        let f = features("whats the bitcoin price right now");
        assert!(!f.is_empty());
        assert!(f.iter().all(|&i| i < BUCKETS), "a feature landed out of range");
        // Same text, same features — the weights are meaningless otherwise.
        assert_eq!(f, features("Whats the BITCOIN price, right now!"));
        // Nothing in, nothing out.
        assert!(features("   ???   ").is_empty());
    }

    #[test]
    fn a_drawing_is_told_from_words_that_only_look_like_one() {
        for asked in [
            "dibujarme un gato",
            "podrías dibujarme una casa?",
            "me la dibujas",
            "pic of a lighthouse",
            "un barco de vela, en dibujo",
            "show me a whale, as a picture not words",
            "me haces un dibujito de una rana",
            "i want an image of a fox",
            "sketch the liver",
            "una rana de dibujos animados muy mona",
            "a cute cartoon frog",
        ] {
            assert!(asks_for_a_drawing(asked), "{asked}");
        }
        for not in [
            "what conclusion can I draw from these numbers",
            "the match ended in a draw",
            "what is the plot of hamlet",
            "dibujo técnico qué asignaturas tiene",
            "cómo se dice dibujar en alemán",
            "la imagen de marca de mi empresa",
            "me gusta aprender a dibujar",
            "how do i draw a horse",
            "write python to draw a circle",
            "esto tiene mala pinta",
            "y q pinta robespierre en todo esto",
            "que pinta el rey en la revolucion",
            "que dibujos animados veías de pequeño",
            "mi serie de dibujos animados favorita es bluey",
            "a cartoon i watched as a kid had a frog in it",
            "which image format is smallest",
        ] {
            assert!(!asks_for_a_drawing(not), "{not}");
        }
        assert!(asks_more_than_a_drawing("dibuja un riñón y dime qué hace"));
        assert!(!asks_more_than_a_drawing("dibuja un riñón con sus partes"));
        assert!(!names_what_to_draw("dibújalo por favor"));
        assert!(names_what_to_draw("dibuja un riñón"));
    }

    #[test]
    fn near_misses_share_patterns() {
        // The reason character runs are in here: Spanish and typos overlap
        // without anyone writing a list of Spanish words.
        let a = features("buscame articulos sobre el sueno");
        let b = features("busca articulos sobre el sueno");
        let shared = a.iter().filter(|x| b.contains(x)).count();
        assert!(
            shared > a.len() / 3,
            "two phrasings of the same request shared almost nothing: {shared} of {}",
            a.len()
        );
    }

    /// The weights that actually ship, on messages from the corpus they were
    /// trained on. This is a wiring check, not a quality claim — the honest
    /// quality number comes from the held-out folds the trainer prints (see the
    /// table on `CONFIDENCE_FLOOR`), not anything like this.
    ///
    /// It exists because the failure it catches is silent: if `features`,
    /// `BUCKETS` or the hash ever change without the weights being regenerated,
    /// every pattern lands in a different slot and the router quietly becomes a
    /// random number generator that still compiles.
    #[test]
    fn the_shipped_weights_still_match_the_features_that_made_them() {
        let clear_cases = [
            ("whats the bitcoin price right now", Route::Search),
            ("hazme un juego de pong en html", Route::Code),
            ("cuanto vale el bitcoin ahora mismo", Route::Search),
        ];
        let mut agreed = 0;
        for (text, want) in clear_cases {
            if let Some((got, _)) = classify(text) {
                assert_eq!(got, want, "router disagreed on a message it was trained on: {text}");
                agreed += 1;
            }
        }
        assert!(
            agreed > 0,
            "the shipped weights decided NOTHING on their own training examples —              features and weights have almost certainly drifted apart"
        );
    }

    #[test]
    fn an_empty_or_rubbish_message_is_never_routed() {
        assert!(classify("").is_none());
        assert!(classify("   ").is_none());
        assert!(classify("???").is_none());
    }

    /// The grammar is the whole reason the fallback is trustworthy, so what it
    /// permits is checked rather than assumed. Every label it can produce must
    /// parse, and nothing outside it may.
    #[test]
    fn the_route_grammar_permits_exactly_the_routes() {
        let grammar = crate::inference::ROUTE_GRAMMAR;
        for route in Route::ALL {
            assert!(
                grammar.contains(&format!("\"{}\"", route.label())),
                "{} is a route the grammar cannot produce",
                route.label()
            );
        }
        // A route the grammar allows but nothing can parse would strand the
        // fallback on an answer it asked for.
        for quoted in grammar.split('"').skip(1).step_by(2) {
            assert!(
                Route::from_label(quoted).is_some(),
                "the grammar can emit {quoted:?}, which is not a route"
            );
        }
        // CALENDAR left on 2026-09-22 and must not linger here.
        assert!(!grammar.contains("CALENDAR"));
    }

    #[test]
    fn labels_round_trip() {
        for route in Route::ALL {
            assert_eq!(Route::from_label(route.label()), Some(route));
        }
        assert_eq!(Route::from_label("  search  "), Some(Route::Search));
        assert_eq!(Route::from_label("CALENDAR"), None);
        assert_eq!(Route::from_label("anything else"), None);
    }
}
