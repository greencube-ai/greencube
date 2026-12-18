//! Websites the way decks work: the engine writes the words, code owns the look
//! and the buttons. Left to plan a clothing site by itself, E2B wrote seven files
//! around an invented Firebase and router in 9 minutes, E4B took 15, and both came
//! back plain with buttons that did nothing (robot, 2026-10-31). A form under a
//! grammar works on any engine, and what it fills is drawn by the code below.
//!
//! The result is an ordinary index.html, style.css and script.js, so the person
//! owns it and every later change works as on any other project. The look lives in
//! CSS variables, so a colour or a size is changed here, without the engine.

use serde_json::Value;

const MARK: &str = r#"<meta name="generator" content="GreenCube site">"#;

/// The looks. Each is more than a palette: type, shape and hero layout differ.
/// `bg, surface, ink, soft, line, accent` and the fonts; the rest is in `CSS`.
struct Look {
    id: &'static str,
    bg: &'static str,
    surface: &'static str,
    ink: &'static str,
    soft: &'static str,
    line: &'static str,
    accent: &'static str,
    second: &'static str,
    head: &'static str,
    body: &'static str,
    radius: &'static str,
}

const SERIF: &str = "Georgia,'Times New Roman',serif";
const SANS: &str = "'Segoe UI',system-ui,-apple-system,Roboto,Arial,sans-serif";
const WIDE: &str = "'Arial Black','Segoe UI Black',Impact,'Segoe UI',sans-serif";

const LOOKS: &[Look] = &[
    Look { id: "atelier", bg: "#f6f1e7", surface: "#fffdf8", ink: "#1f1a14", soft: "#5f574b", line: "#ddd4c3", accent: "#a2452c", second: "#e3c9a0", head: SERIF, body: SANS, radius: "2px" },
    Look { id: "street", bg: "#ffffff", surface: "#f2f2f0", ink: "#0d0d0d", soft: "#4a4a4a", line: "#0d0d0d", accent: "#2b3bff", second: "#d8ff3e", head: WIDE, body: SANS, radius: "0" },
    Look { id: "bloom", bg: "#fff6f3", surface: "#ffffff", ink: "#33212b", soft: "#6e5560", line: "#f3d9d6", accent: "#c8416e", second: "#ffd2b8", head: SANS, body: SANS, radius: "22px" },
    Look { id: "noir", bg: "#121110", surface: "#1d1b19", ink: "#f4efe6", soft: "#b5ad9f", line: "#35312c", accent: "#d9a94e", second: "#5b4a2c", head: SERIF, body: SANS, radius: "4px" },
    Look { id: "grove", bg: "#f0f2e6", surface: "#fbfcf4", ink: "#1e2a1a", soft: "#51604a", line: "#d0d8bd", accent: "#3f6b34", second: "#c9d79a", head: SERIF, body: SANS, radius: "12px" },
    Look { id: "studio", bg: "#f5f7fb", surface: "#ffffff", ink: "#131b2e", soft: "#4f5b75", line: "#dde3ef", accent: "#2456d6", second: "#bcd0ff", head: SANS, body: SANS, radius: "10px" },
];

fn look(id: &str) -> &'static Look {
    LOOKS.iter().find(|look| look.id == id).unwrap_or(&LOOKS[0])
}

/// What a request's own words say about the look. Left to choose in a form, every
/// engine took the first on the list: ten sites, one look (robot, 2026-10-31).
const LOOK_WORDS: &[(&str, &[&str])] = &[
    ("noir", &["dark", "oscuro", "oscura", "night", "noche", "luxury", "lujo", "elegant", "elegante", "jewelry", "jewellery", "joyeria", "wine", "vino", "vinos", "cocktail", "cocteles", "bar", "premium"]),
    ("street", &["bold", "street", "streetwear", "urban", "urbano", "urbana", "skate", "edgy", "atrevido", "atrevida", "punk", "rock", "band", "banda", "concert", "concierto", "festival", "gym", "gimnasio", "boxing", "boxeo", "tattoo", "tatuajes", "barber", "barberia", "clothing", "ropa"]),
    ("bloom", &["cute", "fun", "playful", "bright", "cheerful", "colorful", "colourful", "alegre", "divertido", "divertida", "kids", "ninos", "pet", "pets", "dog", "dogs", "perro", "perros", "mascotas", "canina", "flower", "flowers", "flores", "floristeria", "beauty", "belleza", "nails", "unas", "salon", "peluqueria", "cake", "cakes", "pasteleria", "tartas", "wedding", "boda", "bodas"]),
    ("grove", &["nature", "natural", "eco", "organic", "organico", "organica", "green", "garden", "jardin", "jardineria", "vegan", "vegano", "vegana", "farm", "granja", "plants", "plantas", "yoga", "nonprofit", "ong", "charity", "shelter", "refugio", "tea", "te", "hiking", "senderismo"]),
    ("atelier", &["warm", "calido", "calida", "cream", "crema", "wood", "madera", "vintage", "classic", "clasico", "clasica", "rustic", "rustico", "rustica", "cafe", "cafeteria", "coffee", "restaurant", "restaurante", "bakery", "panaderia", "books", "libros", "libreria", "photographer", "fotografo", "fotografa", "photography", "fotografia", "art", "arte", "artist", "artista"]),
    ("studio", &["clean", "limpio", "limpia", "minimal", "minimalist", "minimalista", "modern", "moderno", "moderna", "tech", "software", "startup", "consulting", "consultoria", "consultant", "lawyer", "abogado", "abogada", "abogados", "dentist", "dentista", "clinic", "clinica", "accounting", "contable", "gestoria", "developer", "programador", "academy", "academia", "school", "escuela"]),
];

fn look_named(words: &[&str]) -> Option<&'static Look> {
    LOOK_WORDS.iter().find(|(_, names)| words.iter().any(|word| names.contains(word))).map(|(id, _)| look(id))
}

fn look_for(request: &str) -> &'static Look {
    let plain = crate::routing::normalize(request);
    let words: Vec<&str> = plain.split_whitespace().collect();
    look_named(&words).unwrap_or_else(|| {
        let hash = request.bytes().fold(5381usize, |acc, byte| acc.wrapping_mul(33).wrapping_add(byte as usize));
        &LOOKS[hash % LOOKS.len()]
    })
}

/// A page by any name, said for what it is for: "página de bienvenida para mi club",
/// "a one-pager for my bakery", "micrositio para la boda". Lists of page names kept
/// missing the next one: 0 of 5 new names made a page (robot, 2026-11-03). Not a page
/// of a book or a report, a colouring page, a social network's page, or "page 3".
fn page_named_for_a_purpose(plain: &str) -> bool {
    let spaced = format!(" {plain} ");
    const PAGE: &[&str] = &[" page ", " pagina ", " one pager ", " one-pager ", " onepager ", " microsite ", " micrositio ", " minisite ", " minisitio "];
    const FOR: &[&str] = &[
        " for my ", " for our ", " for a ", " for an ", " for the ", " para mi ", " para mis ", " para la ", " para el ", " para los ", " para las ", " para una ", " para un ",
        " para nuestra ", " para nuestro ",
    ];
    const NOT: &[&str] = &[
        "book", "libro", "pdf", "document", "documento", "article", "articulo", "essay", "ensayo", "report", "informe", "notebook", "cuaderno", "diary", "diario", "magazine", "revista",
        "newspaper", "periodico", "comic", "coloring", "colouring", "colorear", "facebook", "instagram", "linkedin", "tiktok", "twitter", "youtube", "wikipedia", "cover", "portada",
        "title", "titulo",
    ];
    let Some(at) = PAGE.iter().filter_map(|page| spaced.find(page)).min() else { return false };
    let numbered = spaced[at..].split_whitespace().nth(1).is_some_and(|next| next.chars().next().is_some_and(|c| c.is_ascii_digit()));
    !numbered && FOR.iter().any(|f| spaced[at..].contains(f)) && !plain.split_whitespace().any(|w| NOT.contains(&w))
}

/// Whether this asks for a new website, not an app or a tool. Anything that needs
/// logic of its own goes to the planned build, which can write it.
pub fn asks_for_a_website(request: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(request));
    let has = |list: &[&str]| list.iter().any(|word| plain.contains(&format!(" {word} ")));
    const SITE: &[&str] = &[
        "website", "websites", "web site", "web page", "webpage", "site", "landing page", "landing", "homepage", "home page",
        "portfolio", "online store", "online shop", "storefront", "sitio web", "sitio", "pagina web", "web", "pagina de aterrizaje",
        "tienda online", "tienda en linea", "portafolio", "webseite", "site web", "sito web", "site internet", "strona", "сайт", "网站", "網站", "ウェブサイト", "웹사이트",
    ];
    // Only what needs logic of its own. "We fix leaks" is a plumber, "todo" is Spanish
    // for "all", "next to the beach" is an address (robot, 2026-10-31).
    const NOT_A_SITE: &[&str] = &[
        "app", "aplicacion", "game", "juego", "calculator", "calculadora", "calendar", "calendario", "todo list", "tracker", "dashboard", "login", "signup",
        "database", "base de datos", "backend", "api", "react", "vue", "angular", "svelte", "nextjs", "node", "python", "php", "django",
        "wordpress", "scraper", "quiz", "timer", "chatbot", "blog", "wiki", "forum", "foro", "debug",
    ];
    (has(SITE) || page_named_for_a_purpose(plain.trim())) && !has(NOT_A_SITE)
}

/// A site asked for in the chat, where a question about one is also common: "what
/// is a website" and "how much does a web cost" are not requests. Any page at all
/// with this shape is asked for, including one that needs logic of its own.
pub fn chat_asks_for_a_web(request: &str) -> bool {
    let plain = crate::routing::normalize(request);
    let spaced = format!(" {plain} ");
    if asks_for_a_small_tool(&plain) {
        return true;
    }
    const NAMES: &[&str] = &[
        " website ", " websites ", " web site ", " web page ", " webpage ", " site ", " landing page ", " landing ", " homepage ", " home page ", " portfolio ",
        " sitio web ", " sitio ", " pagina web ", " una web ", " mi web ", " la web ", " tu web ", " su web ", " nuestra web ", " portafolio ", " tienda online ", " online store ", " online shop ",
        // "Una página" alone may be of a book; one where people do something is a site.
        " una pagina donde ", " una pagina para ", " una pagina que ", " una pagina con ",
        // The kinds of page by name: "página de aterrizaje para una academia" was text on
        // all three engines (robot, 2026-11-02).
        " pagina de aterrizaje ", " pagina de inicio ", " pagina de presentacion ", " pagina de ventas ", " pagina de captura ", " sales page ",
        // The same in English: "a page where I can type a quote".
        " a page where ", " a page that ", " a page to ", " a page with ",
    ];
    let for_a_purpose = page_named_for_a_purpose(&plain);
    let opens_with_web = plain.starts_with("web ");
    if !for_a_purpose && !opens_with_web && !NAMES.iter().any(|name| spaced.contains(name)) {
        return false;
    }
    // Asking for advice, tips, pricing or negotiation guidance is prose, not a request to build a live page.
    const ADVICE_TALK: &[&str] = &[
        " tips ", " advice ", " consejos ", " recomendaciones ", " negotiating ", " negotiate ", " negociar ",
        " pricing ", " rate ", " rates ", " tarifas ", " reasons ",
    ];
    if ADVICE_TALK.iter().any(|cue| spaced.contains(cue)) {
        return false;
    }
    const QUESTIONS: &[&str] = &[
        "what ", "why ", "how ", "when ", "where ", "who ", "which ", "is ", "are ", "does ", "do ", "should ", "que ", "por que ", "como ", "cuando ", "cuanto ", "cuanta ", "donde ", "quien ",
        "cual ", "es ", "tengo que ", "debo ",
    ];
    if QUESTIONS.iter().any(|question| plain.starts_with(question)) {
        return false;
    }
    // Something about a site that already exists: "i want my site to rank higher".
    const ABOUT_ONE: &[&str] = &[
        " seo ", " google ", " rank ", " ranking ", " posicionar ", " posicionamiento ", " traffic ", " trafico ", " visitas ", " hosting ", " dominio ", " domain ", " down ", " caida ", " lenta ", " slow ",
        " hacked ", " hackeada ", " analytics ", " cookies ", " gdpr ", " rgpd ", " better ", " mejor ", " vs ", " wordpress ", " shopify ", " wix ",
    ];
    if ABOUT_ONE.iter().any(|about| spaced.contains(about)) {
        return false;
    }
    // Asked for, or just named first: "portfolio site for me", "web para vender mis pulseras".
    const ASKS: &[&str] = &[
        " make ", " build ", " create ", " write ", " design ", " need ", " want ", " give me ", " generate ", " hazme ", " haz ", " crea ", " creame ", " dame ", " quiero ", " necesito ", " disena ",
        " disename ", " genera ", " generame ", " construye ", " construyeme ", " programa ", " code it ", " codea ", " hacerla ", " la puedes hacer ",
    ];
    const OPENS: &[&str] = &[
        "web ", "website ", "webpage ", "web page ", "site ", "small site ", "landing ", "portfolio ", "one page site ", "pagina web ", "una web ", "una pagina web ", "una landing ", "un sitio ", "sitio web ",
        "a website ", "a site ", "a web page ", "a landing ", "homepage ", "online store ", "tienda online ",
        "pagina de aterrizaje ", "pagina de inicio ", "pagina de presentacion ", "pagina de ventas ", "pagina de captura ", "una pagina de ", "sales page ",
        // A page said by what it does, with no verb before: "a page where I can type a quote".
        "a page where ", "a page that ", "a page to ", "a page with ", "una pagina donde ", "una pagina para ", "una pagina que ", "una pagina con ",
    ];
    // A page for something, named in its first words: "página de reservas para…".
    let named_first = for_a_purpose && plain.split_whitespace().take(4).any(|w| matches!(w, "page" | "pagina" | "one-pager" | "onepager" | "pager" | "microsite" | "micrositio" | "minisite" | "minisitio"));
    ASKS.iter().any(|ask| spaced.contains(ask)) || OPENS.iter().any(|open| plain.starts_with(open)) || named_first
}

/// A small tool that lives on a page: "conversor de euros a dólares", "countdown to
/// my exam". What these are for needs a working box, and text about converting
/// cannot be that (robot, 2026-11-02). Buying one, or one in a language that is not
/// the page's, is something else.
fn asks_for_a_small_tool(plain: &str) -> bool {
    let spaced = format!(" {plain} ");
    const TOOLS: &[&str] = &[
        " calculator ", " calculators ", " calculadora ", " converter ", " conversor ", " convertidor ", " countdown ", " cuenta atras ", " cuenta regresiva ", " timer ", " temporizador ",
        " cronometro ", " stopwatch ", " generator ", " generador ",
    ];
    // A list is text unless things go on and off it.
    const LISTS: &[&str] = &[" to do list ", " todo list ", " to-do list ", " lista de tareas ", " lista de cosas "];
    const CHANGES: &[&str] = &[" add ", " remove ", " delete ", " tick ", " anadir ", " agregar ", " borrar ", " quitar ", " tachar ", " marcar "];
    let named = TOOLS.iter().any(|tool| spaced.contains(tool))
        || (LISTS.iter().any(|list| spaced.contains(list)) && CHANGES.iter().any(|change| spaced.contains(change)));
    if !named {
        return false;
    }
    const QUESTIONS: &[&str] = &["what ", "whats ", "why ", "how ", "when ", "where ", "who ", "which ", "is ", "are ", "does ", "do ", "should ", "que ", "por que ", "como ", "cuando ", "cuanto ", "cuanta ", "donde ", "quien ", "cual ", "es ", "tengo que ", "debo "];
    if QUESTIONS.iter().any(|question| plain.starts_with(question)) {
        return false;
    }
    const ELSE: &[&str] = &[
        " buy ", " comprar ", " compro ", " recommend ", " recomiendas ", " recomienda ", " best ", " mejor ", " python ", " java ", " c++ ", " rust ", " excel ", " script ", " function ", " funcion ", " arduino ",
        " my calculator ", " mi calculadora ", " the calculator ", " la calculadora ", " casio ", " exam calculator ",
    ];
    if ELSE.iter().any(|other| spaced.contains(other)) {
        return false;
    }
    const ASKS: &[&str] = &[" make ", " build ", " create ", " need ", " want ", " give me ", " generate ", " hazme ", " haz ", " crea ", " creame ", " dame ", " quiero ", " necesito ", " genera ", " generame ", " programa "];
    // Or just named, with little before it: "unit converter for km", "lista de tareas donde".
    let named_first = TOOLS.iter().chain(LISTS).any(|tool| spaced.find(tool).is_some_and(|at| spaced[..at].split(' ').filter(|w| !w.is_empty()).count() <= 2));
    ASKS.iter().any(|ask| spaced.contains(ask)) || named_first
}

/// A site in the chat that the form can draw. Anything with logic of its own, or
/// that also asks for another card, stays with the engine.
pub fn chat_asks_for_a_site(request: &str) -> bool {
    let named_by_use = crate::routing::normalize(request).replace("una pagina", "una web");
    chat_asks_for_a_web(request) && !asks_for_a_small_tool(&crate::routing::normalize(request)) && asks_for_a_website(&named_by_use)
}

/// The drawn site as the one page a chat card holds, its look and buttons inside it.
pub fn single_page(files: &[(String, String)]) -> Option<String> {
    let file = |wanted: &str| files.iter().find(|(name, _)| name == wanted).map(|(_, text)| text.as_str());
    let page = file("index.html")?;
    let with_style = page.replacen("<link rel=\"stylesheet\" href=\"style.css\">", &format!("<style>\n{}\n</style>", file("style.css")?), 1);
    Some(with_style.replacen("<script src=\"script.js\"></script>", &format!("<script>\n{}\n</script>", file("script.js")?), 1))
}

/// The form a chat page was drawn from, kept inside the page so a change asked for in
/// the chat can be made the Code tab's way. Inert: JSON, never run.
const CHAT_FORM: &str = r#"<script type="application/json" id="gc-site">"#;

/// The chat page with the request and form it was drawn from put inside it.
pub fn page_with_form(page: &str, request: &str, form: &Value) -> String {
    let kept = format!("{CHAT_FORM}{}</script>\n", kept_form(request, form).replace("</", "<\\/"));
    match page.rfind("</body>") {
        Some(at) => format!("{}{kept}{}", &page[..at], &page[at..]),
        None => format!("{page}\n{kept}"),
    }
}

/// A chat page `site_kit` drew, taken apart again: the request and form behind it,
/// and the page as its three files.
pub struct ChatSite {
    pub request: String,
    pub form: Value,
    pub index: String,
    pub css: String,
    pub script: String,
}

pub fn chat_site(text: &str) -> Option<ChatSite> {
    let between = |from: &str, to: &str| -> Option<(usize, usize)> {
        let start = text.find(from)? + from.len();
        Some((start, start + text[start..].find(to)?))
    };
    let (start, end) = between(CHAT_FORM, "</script>")?;
    let kept: Value = serde_json::from_str(&text[start..end]).ok()?;
    let (css_from, css_to) = between("<style>\n", "\n</style>")?;
    let (script_from, script_to) = between("<script>\n", "\n</script>")?;
    let (css, script) = (text[css_from..css_to].to_string(), text[script_from..script_to].to_string());
    let page_from = text.find("<!doctype html>")?;
    let page_to = text.find("</html>")? + "</html>".len();
    let page_to = page_to + usize::from(text[page_to..].starts_with('\n'));
    let index = text[page_from..page_to]
        .replacen(&format!("{CHAT_FORM}{}</script>\n", &text[start..end]), "", 1)
        .replacen(&format!("<style>\n{css}\n</style>"), "<link rel=\"stylesheet\" href=\"style.css\">", 1)
        .replacen(&format!("<script>\n{script}\n</script>"), "<script src=\"script.js\"></script>", 1);
    index.contains(MARK).then(|| ChatSite { request: kept.get("request").and_then(Value::as_str).unwrap_or("").to_string(), form: kept.get("form").cloned().unwrap_or(Value::Null), index, css, script })
}

/// The look a drawn page has now, by its class.
pub fn look_of(index: &str) -> Option<&'static str> {
    LOOKS.iter().find(|look| index.contains(&format!("class=\"s-{}\"", look.id))).map(|look| look.id)
}

/// Right after a site, one more for something else: "hazme otra para mi gimnasio",
/// "now one for my gym". No word for a site in it, so it came back as text (robot,
/// 2026-11-03). The request to draw, with the word put in, or None.
pub fn another_site_asked(message: &str) -> Option<String> {
    let plain = crate::routing::normalize(message);
    let spaced = format!(" {plain} ");
    if crate::routing::opens_as_a_question(message) || plain.split_whitespace().count() > 30 {
        return None;
    }
    const ANOTHER: &[&str] = &[" another ", " one more ", " now one ", " a new one ", " otra ", " otro ", " una para ", " uno para ", " otra mas ", " otra igual "];
    const FOR: &[&str] = &[" for ", " para "];
    (ANOTHER.iter().any(|a| spaced.contains(a)) && FOR.iter().any(|f| spaced.contains(f))).then(|| {
        let spanish = [" otra ", " otro ", " una para ", " uno para ", " para "].iter().any(|w| spaced.contains(w));
        format!("{} {message}", if spanish { "web" } else { "website" })
    })
}

/// A message that changes the site just drawn: "make it blue", "añade un plato",
/// "cambia el título". Not thanks, not a question about it, not a new site.
pub fn asks_to_change_the_site(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let spaced = format!(" {plain} ");
    if crate::routing::opens_as_a_question(message) || plain.split_whitespace().count() > 30 {
        return false;
    }
    const ANOTHER: &[&str] = &[" another ", " a new ", " otra ", " otro ", " nueva ", " nuevo ", " a website ", " a site ", " a web ", " una web ", " una pagina ", " un sitio "];
    if ANOTHER.iter().any(|a| spaced.contains(a)) {
        return false;
    }
    const CHANGE: &[&str] = &[
        "change", "make", "put", "add", "remove", "delete", "replace", "rename", "use", "swap", "move", "more", "less", "bigger", "smaller", "darker", "lighter", "instead", "color",
        "colour", "colors", "colours", "cambia", "cambiale", "cambiar", "pon", "ponle", "ponlo", "ponla", "hazlo", "hazla", "haz", "anade", "anadele", "agrega", "agregale", "quita",
        "quitale", "elimina", "borra", "sustituye", "reemplaza", "usa", "mas", "menos", "grande", "pequeno", "oscuro", "claro", "colores",
    ];
    plain.split_whitespace().any(|w| CHANGE.contains(&w)) || !named_colours(message).is_empty()
}

/// How many things the site offers, when the request says: "4 breads".
fn items_asked(request: &str) -> Option<usize> {
    const WORDS: &[(&str, usize)] = &[
        ("three", 3), ("four", 4), ("five", 5), ("six", 6), ("seven", 7), ("eight", 8), ("nine", 9), ("ten", 10),
        ("tres", 3), ("cuatro", 4), ("cinco", 5), ("seis", 6), ("siete", 7), ("ocho", 8), ("nueve", 9), ("diez", 10),
    ];
    const NOT_ITEMS: &[&str] = &["button", "buttons", "boton", "botones", "page", "pages", "paginas", "section", "sections", "secciones", "year", "years", "anos", "color", "colors", "colores"];
    let plain = crate::routing::normalize(request);
    let words: Vec<&str> = plain.split_whitespace().collect();
    words
        .windows(2)
        .find_map(|pair| {
            let count = pair[0].parse::<usize>().ok().or_else(|| WORDS.iter().find(|(word, _)| *word == pair[0]).map(|(_, n)| *n))?;
            ((2..=12).contains(&count) && !NOT_ITEMS.contains(&pair[1])).then_some(count)
        })
}

/// The words on buttons and the form, in the two languages the app can tell for
/// sure. E2B filled these with commas at the end of a long form (robot, 2026-10-31),
/// and code knows them anyway. In any other language the engine writes them.
const LABEL_KEYS: &[&str] = &["add", "cart", "total", "empty", "checkout", "thanks", "ask", "contact", "your_name", "email", "message", "send", "sent", "fill"];
const ENGLISH: &[&str] = &["Add to cart", "Cart", "Total", "Your cart is empty", "Checkout", "Thank you for your order!", "Ask about this", "Contact", "Your name", "Email", "Message", "Send", "Thanks! We will get back to you soon.", "Please fill in every box."];
const SPANISH: &[&str] = &["Añadir a la cesta", "Cesta", "Total", "Tu cesta está vacía", "Pagar", "¡Gracias por tu pedido!", "Preguntar por esto", "Contacto", "Tu nombre", "Correo", "Mensaje", "Enviar", "¡Gracias! Te responderemos pronto.", "Rellena todos los campos."];

fn reads_as_english(request: &str) -> bool {
    const WORDS: &[&str] = &["a", "an", "the", "for", "my", "our", "with", "and", "of", "make", "need", "want", "build", "create", "website", "page", "site", "i", "me", "please"];
    let plain = crate::routing::normalize(request);
    plain.split_whitespace().filter(|word| WORDS.contains(word)).count() >= 2
}

fn labels_known(request: &str) -> Option<&'static [&'static str]> {
    if crate::commands::reads_as_spanish(request) {
        Some(SPANISH)
    } else if reads_as_english(request) {
        Some(ENGLISH)
    } else {
        None
    }
}

/// "no prices just a book a call button": E4B wrote prices and a cart all the same.
fn asks_for_no_prices(request: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(request));
    [" no price", " without price", " sin precio", " no prices", " without prices", " sin precios"].iter().any(|said| plain.contains(said))
}

/// A business that sells things: its items have prices, or the page has no cart. A
/// clothing shop came back with no price on anything (E2B and E4B, robot, 2026-10-31).
fn sells_things(request: &str) -> bool {
    if asks_for_no_prices(request) {
        return false;
    }
    const SELLS: &[&str] = &[
        "shop", "store", "boutique", "brand", "clothing", "clothes", "shoes", "jewelry", "jewellery", "bakery", "cafe", "coffee", "restaurant", "menu", "pizzeria", "bar", "florist", "prices", "price",
        "tienda", "marca", "ropa", "zapatos", "zapateria", "joyeria", "panaderia", "pasteleria", "cafeteria", "restaurante", "carta", "floristeria", "precios", "precio", "vendo", "vender", "sell", "sells", "selling",
    ];
    let plain = crate::routing::normalize(request);
    plain.split_whitespace().any(|word| SELLS.contains(&word))
}

/// Buttons that show and hide things only when the request wants them: asked for
/// nothing, E2B made two called "Show" and "Hide" (robot, 2026-10-31).
fn wants_panels(request: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(request));
    ["button", "buttons", "boton", "botones", "hide", "toggle", "oculta", "ocultar", "desplegable", "show or hide"].iter().any(|word| plain.contains(&format!(" {word} ")))
}

#[cfg(test)]
mod chat_asks_tests {
    use super::*;

    #[test]
    fn a_small_tool_is_a_page_and_talk_about_one_is_not() {
        for asked in ["make me a tip calculator", "calculadora de iva", "length converter for inches and cm", "hazme un temporizador de 25 minutos", "lista de tareas para anadir y borrar", "stopwatch with big digits"] {
            assert!(chat_asks_for_a_web(asked), "{asked}");
            assert!(!chat_asks_for_a_site(asked), "{asked}");
        }
        for not in ["which calculator should i buy for physics", "my calculator says 12, is that right", "cuanto cuesta una calculadora", "write a python timer", "lista de tareas para limpiar la casa", "como se dice countdown en frances"] {
            assert!(!chat_asks_for_a_web(not), "{not}");
        }
        assert!(chat_asks_for_a_site("quiero una pagina donde la gente vea mis precios"));
    }

    #[test]
    fn a_chat_page_is_taken_apart_into_what_drew_it() {
        let request = "web para mi panaderia Miga en Alicante";
        let form = serde_json::json!({"name": "Miga", "tagline": "Pan de verdad", "items": [{"name": "Hogaza", "detail": "Masa madre", "price": "4 €"}]});
        let files = render(&form, request).expect("drawn");
        let page = page_with_form(&single_page(&files).unwrap(), request, &form);
        let site = chat_site(&format!("<greencube_webpage title=\"Miga\">\n{page}\n</greencube_webpage>")).expect("taken apart");
        assert_eq!(site.request, request);
        assert_eq!(site.form, form);
        assert_eq!(site.index, files[0].1);
        assert_eq!(site.css, files[1].1);
        assert_eq!(site.script, files[2].1);
        assert!(chat_site(&single_page(&files).unwrap()).is_none());
    }

    #[test]
    fn another_site_after_one_is_a_site() {
        for again in ["hazme otra para mi gimnasio", "now one for my sister's yoga studio", "and another for the bakery next door", "una para mi taller tambien"] {
            assert!(another_site_asked(again).is_some_and(|request| chat_asks_for_a_site(&request)), "{again}");
        }
        for not in ["another question: how do I put it online?", "make it blue", "thanks!"] {
            assert!(another_site_asked(not).is_none(), "{not}");
        }
    }

    #[test]
    fn a_change_to_the_site_is_told_from_thanks_a_question_or_a_new_one() {
        for change in ["make it blue", "ponlo en verde", "añade un pan de centeno a 3 €", "cambia el título a Miga Bakery", "remove the prices", "darker please", "rojo y negro"] {
            assert!(asks_to_change_the_site(change), "{change}");
        }
        for not in ["thanks!", "how do I put it online?", "now make a website for my gym", "hazme otra para mi tienda", "perfecto"] {
            assert!(!asks_to_change_the_site(not), "{not}");
        }
    }

    #[test]
    fn a_site_asked_for_in_the_chat_is_told_from_a_question_about_one() {
        for asked in [
            "hazme una web para mi panaderia",
            "landing page for a roofer",
            "small site for my band",
            "web para mi academia de baile",
            "i need a one page site for my dentist",
            "pagina de ventas para mi curso de guitarra, con un boton de comprar",
            "Página de inicio para un club de ajedrez",
            "pagina de contacto para mi taller de bicis",
            "a one-pager for our choir, rehearsal times and how to join",
            "micrositio para la fiesta de fin de curso",
            "event page for the school's charity run",
            "a page with a timer that counts how long I study",
            "una pagina donde pueda apuntar lo que gasto cada dia",
        ] {
            assert!(chat_asks_for_a_web(asked), "{asked}");
        }
        for not in [
            "what is a website",
            "cuanto cuesta hacer una web",
            "how do i make a website",
            "la web no me carga",
            "my site is down",
            "como funciona la web",
            "summarise page 3 for my history class",
            "make a cover page for my science report",
            "a colouring page for my daughter, a cat",
            "write a facebook page post for my shop",
            "give me tips for setting a freelance web design rate",
            "advice on negotiating web development pricing with a client",
            "explain how web servers handle concurrent connections",
        ] {
            assert!(!chat_asks_for_a_web(not), "{not}");
        }
        assert!(!chat_asks_for_a_site("hazme una web de una calculadora"));
        assert!(chat_asks_for_a_site("hazme una web para mi panaderia"));
    }

    #[test]
    fn the_chat_page_holds_its_own_look_and_buttons() {
        let files = vec![
            ("index.html".to_string(), "<head><link rel=\"stylesheet\" href=\"style.css\"></head><script src=\"script.js\"></script>".to_string()),
            ("style.css".to_string(), "a{}".to_string()),
            ("script.js".to_string(), "b()".to_string()),
        ];
        let page = single_page(&files).unwrap();
        assert!(page.contains("a{}") && page.contains("b()") && !page.contains("href=\"style.css\""));
    }
}

pub fn form_prompt(request: &str) -> String {
    let panels = if wants_panels(request) { " Panels are the show-or-hide buttons the request asks for." } else { "" };
    let labels = if labels_known(request).is_some() { "" } else { " Labels are the short words on its buttons and form." };
    format!(
        "Website request: {request}\n\n\
         Fill in the form for this website, in the language of the request. Keep every name, number and fact the request gives. \
         With no name given, invent a distinctive one; never leave a blank to fill in. Items are only what it really sells or offers, each specific. \
         {price_words} Emoji is the one that best shows that item.{panels}{labels}",
        price_words = if sells_things(request) { "Each item has a realistic price." } else { "Price is empty if nothing is sold." },
    )
}

pub fn form_grammar(request: &str) -> String {
    // Two to six when no number was given: three services stayed three, not three
    // and "Contact Us", "Gallery", "Add More Services" (E2B, robot, 2026-10-31).
    let more = match items_asked(request) {
        Some(count) => format!("{{{}}}", count.max(1) - 1),
        None => "{1,5}".to_string(),
    };
    let panels = if wants_panels(request) { r#"",\"panels\":[" panels "]""# } else { "" };
    let labels = if labels_known(request).is_some() {
        String::new()
    } else {
        format!(
            r#"",\"labels\":{{{}}}""#,
            LABEL_KEYS
                .iter()
                .enumerate()
                .map(|(at, key)| {
                    let kind = if matches!(*key, "empty" | "thanks" | "sent" | "fill") { "line" } else { "short" };
                    format!(r#"{}\"{key}\":" {kind} ""#, if at == 0 { "" } else { "," })
                })
                .collect::<String>()
        )
    };
    format!(
        r#"root ::= "{{\"name\":" title ",\"emoji\":" emoji ",\"tagline\":" line ",\"intro\":" text ",\"hero_button\":" short ",\"items_title\":" title ",\"items\":[" item ("," item){more} "],\"story_title\":" title ",\"story\":" text {panels} {labels} "}}"
item ::= "{{\"name\":" title ",\"emoji\":" emoji ",\"detail\":" line ",\"price\":" price "}}"
panels ::= (panel ("," panel){{0,2}})?
panel ::= "{{\"button\":" short ",\"text\":" text "}}"
short ::= "\"" first char{{1,36}} "\""
title ::= "\"" first char{{1,70}} "\""
line ::= "\"" first char{{4,150}} "\""
text ::= "\"" first char{{10,520}} "\""
price ::= {price_rule}
emoji ::= "\"" [\U00002600-\U0010FFFF]{{1,3}} "\""
first ::= [^"\\\n\[\]{{}}<> 0-9.,;:!?()*_#@=+/|~-]
char ::= [^"\\\n\[\]{{}}<>]
"#,
        panels = panels,
        labels = labels,
        price_rule = if asks_for_no_prices(request) {
            r#""\"\"""#.to_string()
        } else {
            format!(r#""\"" ([0-9€$£¥] [^"\\\n\[\]{{}}<>]{{0,11}}){} "\"""#, if sells_things(request) { "" } else { "?" })
        },
    )
}

/// What the form's length cut off goes, back to the last full sentence, and marks
/// meant as markdown go: "we set the *v*" (E4B, robot, 2026-10-31).
fn finished_sentences(text: &str) -> String {
    let plain = text.replace(['*', '`'], "");
    let plain = plain.trim();
    if plain.ends_with(['.', '!', '?', '…', ':', ')', '"', '»']) {
        return plain.to_string();
    }
    match plain.rfind(['.', '!', '?']) {
        Some(at) if at >= 8 => plain[..=at].to_string(),
        _ => plain.to_string(),
    }
}

/// An item's description, without the price it repeats and cut at a full sentence:
/// "Limited stock. Price: $149", "Available in Grey and Deep-" (E2B, robot, 2026-10-31).
fn without_its_price(detail: &str) -> String {
    let lower = crate::text_safe::lower(&detail);
    let end = ["price:", "precio:", "price ", "precio "].iter().filter_map(|mark| lower.find(mark)).min();
    // Lower case can change a length, so only a cut that lands inside the original.
    let kept = end.and_then(|at| detail.get(..at)).unwrap_or(detail);
    finished_sentences(kept)
}

fn escape(text: &str) -> String {
    text.trim().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A name no business has: what small engines write when none was given.
fn is_placeholder_name(name: &str) -> bool {
    let plain = crate::routing::normalize(name);
    plain.is_empty() || ["brandname", "brand name", "your brand", "company name", "your name", "business name", "nombre de", "tu marca", "mi marca", "my brand"].iter().any(|word| plain.contains(word))
}

/// "Welcome to The Alchemist's Bean, where...": the business name the page's text already uses.
fn name_in_text(form: &Value) -> Option<String> {
    let texts: Vec<String> = match form {
        Value::Object(map) => map.values().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    };
    for text in texts {
        for opener in ["Welcome to ", "Bienvenido a ", "Bienvenidos a ", "Benvinguts a ", "Bienvenue chez ", "Bienvenue à ", "Benvenuti da ", "Willkommen bei "] {
            let Some(at) = text.find(opener) else { continue };
            let rest = &text[at + opener.len()..];
            let name: String = rest.chars().take_while(|c| !matches!(c, ',' | '.' | '!' | ';' | ':' | '\n' | '(')).collect();
            let name = name.trim();
            let words: Vec<&str> = name.split_whitespace().collect();
            let capitalised = words.iter().filter(|w| w.chars().next().is_some_and(char::is_uppercase)).count();
            if !words.is_empty() && words.len() <= 5 && capitalised * 2 >= words.len() && !is_placeholder_name(name) && crate::routing::normalize(name).replace(' ', "") != "greencube" {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn invented_name(request: &str) -> &'static str {
    const NAMES: &[&str] = &["Norte", "Alba", "Lumen", "Ferro", "Oda", "Marea", "Solana", "Vela"];
    let hash = request.bytes().fold(5381usize, |acc, byte| acc.wrapping_mul(33).wrapping_add(byte as usize));
    NAMES[hash % NAMES.len()]
}

/// The colours the person named, in the order named.
fn named_colours(request: &str) -> Vec<&'static str> {
    const COLOURS: &[(&[&str], &str)] = &[
        (&["red", "rojo", "roja"], "#c62828"),
        (&["blue", "azul"], "#1f5fd6"),
        (&["green", "verde"], "#2e7d32"),
        (&["yellow", "amarillo", "amarilla"], "#f2b807"),
        (&["orange", "naranja"], "#e8681a"),
        (&["purple", "violet", "morado", "morada", "violeta", "lila"], "#6d3bd1"),
        (&["pink", "rosa", "rosado"], "#d63384"),
        (&["black", "negro", "negra"], "#111111"),
        (&["teal", "turquoise", "turquesa"], "#0f8b8d"),
        (&["brown", "marron", "cafe"], "#7a4a2b"),
        (&["gold", "dorado", "dorada"], "#c5982d"),
        (&["grey", "gray", "gris"], "#5f6670"),
    ];
    let plain = crate::routing::normalize(request);
    let words: Vec<&str> = plain.split_whitespace().collect();
    let mut found: Vec<(usize, &'static str)> = COLOURS
        .iter()
        .filter_map(|(names, hex)| words.iter().position(|word| names.contains(word)).map(|at| (at, *hex)))
        .collect();
    found.sort();
    found.into_iter().map(|(_, hex)| hex).collect()
}

/// Text readable on a colour: black or white, whichever has more contrast.
fn ink_on(hex: &str) -> &'static str {
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2).unwrap_or("00"), 16).unwrap_or(0) as f64 / 255.0;
    let linear = |c: f64| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    let luminance = 0.2126 * linear(channel(1)) + 0.7152 * linear(channel(3)) + 0.0722 * linear(channel(5));
    if (luminance + 0.05) / 0.05 >= 1.05 / (luminance + 0.05) { "#111111" } else { "#ffffff" }
}

fn root_rule(look: &Look, accent: &str, second: &str, scale: f64, title: f64, button: f64, picture: f64) -> String {
    format!(
        ":root{{--bg:{};--surface:{};--ink:{};--soft:{};--line:{};--accent:{accent};--accent-ink:{};--second:{second};--head:{};--body:{};--radius:{};--scale:{scale:.2};--title:{title:.2};--button:{button:.2};--picture:{picture:.2}}}",
        look.bg, look.surface, look.ink, look.soft, look.line, ink_on(accent), look.head, look.body, look.radius,
    )
}

const CSS: &str = r##"*{box-sizing:border-box}
html{scroll-behavior:smooth;font-size:calc(17px * var(--scale))}
body{margin:0;background:var(--bg);color:var(--ink);font-family:var(--body);line-height:1.6}
.wrap{max-width:1120px;margin:0 auto;padding:0 28px}
h1,h2,h3{font-family:var(--head);line-height:1.08;margin:0}
p{margin:0}
.bar{position:sticky;top:0;z-index:5;background:var(--bg);border-bottom:1px solid var(--line)}
.bar .wrap{display:flex;align-items:center;gap:26px;min-height:70px}
.logo{font-family:var(--head);font-size:1.4rem;font-weight:700;color:var(--ink);text-decoration:none;margin-right:auto}
nav{display:flex;gap:24px}
nav a{color:var(--soft);text-decoration:none;font-size:.92rem}
nav a:hover{color:var(--ink)}
button,.btn{font:inherit;cursor:pointer}
.btn{display:inline-block;background:var(--accent);color:var(--accent-ink);border:2px solid var(--accent);border-radius:var(--radius);padding:calc(.75rem * var(--button)) calc(1.5rem * var(--button));font-size:calc(1rem * var(--button));font-weight:600;text-decoration:none;transition:transform .15s}
.btn:hover{transform:translateY(-2px)}
.btn.quiet{background:transparent;color:var(--ink);border-color:var(--line)}
.cart-open{background:transparent;color:var(--ink);border:1px solid var(--line);border-radius:var(--radius);padding:.45rem .9rem}
.cart-open b{color:var(--accent);margin-left:.35rem}
.menu{display:none;background:transparent;color:var(--ink);border:1px solid var(--line);border-radius:var(--radius);padding:.45rem .8rem}
.hero .wrap{display:grid;grid-template-columns:1.1fr .9fr;gap:56px;align-items:center;padding-top:72px;padding-bottom:72px}
.hero h1{font-size:calc(clamp(2.5rem,6vw,4.6rem) * var(--title));margin-bottom:22px}
.hero p{color:var(--soft);font-size:1.12rem;max-width:34rem;margin-bottom:30px}
.art{border-radius:var(--radius);min-height:calc(180px * var(--picture));overflow:hidden;position:relative;background:var(--second)}
.hero .art{min-height:calc(420px * var(--picture))}
.art:before,.art:after{content:"";position:absolute}
.art span{position:absolute;inset:0;z-index:1;display:grid;place-items:center;font-size:calc(5rem * var(--picture));filter:drop-shadow(0 8px 12px rgba(0,0,0,.22))}
.hero .art span{font-size:calc(11rem * var(--picture))}
.art:has(span){background:linear-gradient(145deg,var(--second),color-mix(in srgb,var(--second) 62%,var(--accent)))}
.art:has(span):before,.art:has(span):after{display:none}
.a0:before{width:70%;height:70%;left:-12%;bottom:-16%;border-radius:50%;background:var(--accent)}
.a0:after{width:38%;height:38%;right:12%;top:12%;background:var(--ink);border-radius:50%}
.a1:before{inset:18% 34% 0 14%;background:var(--accent);border-radius:999px 999px 0 0}
.a1:after{width:30%;height:30%;right:8%;top:10%;background:var(--surface);border-radius:50%}
.a2{background:var(--accent)}
.a2:before{inset:0 50% 0 0;background:var(--second)}
.a2:after{width:46%;height:46%;left:27%;top:27%;background:var(--ink);transform:rotate(45deg)}
.a3{background:var(--ink)}
.a3:before{inset:auto 0 0 0;height:42%;background:var(--accent)}
.a3:after{width:42%;height:42%;left:29%;top:22%;border-radius:50%;background:var(--second)}
.a4:before{inset:0;background:repeating-linear-gradient(135deg,var(--accent) 0 18px,transparent 18px 44px)}
.a4:after{width:44%;height:44%;left:28%;top:28%;background:var(--surface);border-radius:var(--radius)}
.a5{background:var(--surface)}
.a5:before{width:120%;height:60%;left:-10%;bottom:-18%;border-radius:50%;background:var(--accent)}
.a5:after{width:34%;height:34%;left:14%;top:12%;background:var(--second);border-radius:50%}
section.part{padding:72px 0}
section.part h2{font-size:calc(clamp(1.8rem,3.6vw,2.7rem) * var(--title));margin-bottom:34px}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:26px}
.item{background:var(--surface);border:1px solid var(--line);border-radius:var(--radius);overflow:hidden;display:flex;flex-direction:column}
.item .body{padding:20px;display:flex;flex-direction:column;gap:9px;flex:1}
.item h3{font-size:1.2rem}
.item p{color:var(--soft);font-size:.94rem;flex:1}
.item .price{font-weight:700;font-size:1.08rem}
.item .btn{align-self:flex-start;margin-top:6px}
.story{background:var(--surface);border-top:1px solid var(--line);border-bottom:1px solid var(--line)}
.story p{font-size:1.15rem;max-width:44rem;color:var(--soft)}
.panels{display:flex;flex-wrap:wrap;gap:12px;margin-top:30px}
.panel{flex-basis:100%;background:var(--bg);border-left:4px solid var(--accent);padding:16px 20px;color:var(--ink)}
.contact form{display:grid;gap:14px;max-width:560px}
.contact label{display:grid;gap:5px;font-size:.9rem;color:var(--soft)}
.contact input,.contact textarea{font:inherit;color:var(--ink);background:var(--surface);border:1px solid var(--line);border-radius:var(--radius);padding:.7rem .85rem}
.contact textarea{min-height:120px}
.note{min-height:1.5rem;font-weight:600;color:var(--accent)}
footer{border-top:1px solid var(--line);padding:30px 0;color:var(--soft);font-size:.9rem}
.drawer{position:fixed;inset:0 0 0 auto;width:min(400px,100%);background:var(--surface);border-left:1px solid var(--line);padding:26px;z-index:9;display:flex;flex-direction:column;gap:14px;overflow:auto;box-shadow:-12px 0 40px rgba(0,0,0,.18)}
.drawer[hidden],.panel[hidden]{display:none}
.drawer-head{display:flex;justify-content:space-between;align-items:center}
.drawer-head h3{font-size:1.4rem}
.line{display:flex;justify-content:space-between;align-items:center;gap:10px;padding-bottom:10px;border-bottom:1px solid var(--line)}
.line span{flex:1}
.line button,.close{background:transparent;color:var(--ink);border:1px solid var(--line);border-radius:var(--radius);min-width:2rem;padding:.2rem .5rem}
.total{font-weight:700;font-size:1.1rem}
.s-street h1,.s-street h2{text-transform:uppercase;letter-spacing:-.02em}
.s-street .bar{border-bottom-width:3px}
.s-street .item,.s-street .story{border-width:2px}
.s-street .hero .art{transform:rotate(-1.5deg)}
.s-atelier .hero .wrap{grid-template-columns:1fr 1fr}
.s-atelier h1{font-weight:400;font-style:italic}
.s-noir h1,.s-noir h2{font-weight:400;letter-spacing:.01em}
.s-bloom .hero .art{border-radius:48% 52% 44% 56%}
.s-grove .hero .wrap{grid-template-columns:.9fr 1.1fr}
.s-grove .hero .art{order:-1}
.s-studio .hero .wrap{grid-template-columns:1.25fr .75fr}
@media (max-width:760px){
.hero .wrap,.s-atelier .hero .wrap,.s-grove .hero .wrap,.s-studio .hero .wrap{grid-template-columns:1fr;gap:30px;padding-top:40px;padding-bottom:40px}
.hero .art{min-height:calc(240px * var(--picture))}
.menu{display:block}
nav{display:none;position:absolute;left:0;right:0;top:70px;background:var(--bg);flex-direction:column;padding:18px 28px;border-bottom:1px solid var(--line)}
nav.open{display:flex}
section.part{padding:48px 0}
}
"##;

const SCRIPT: &str = r##"const page = document.body.dataset;
const cart = new Map();
const openCart = document.getElementById("cart-open");
const drawer = document.getElementById("drawer");

function priceOf(text) {
  const digits = (text || "").replace(/[^0-9.,]/g, "").replace(",", ".");
  const value = parseFloat(digits);
  return Number.isFinite(value) ? value : 0;
}

function drawCart() {
  const lines = document.getElementById("lines");
  const note = document.getElementById("cart-note");
  lines.textContent = "";
  note.textContent = "";
  let count = 0;
  let total = 0;
  let sign = "";
  cart.forEach((entry, name) => {
    count += entry.count;
    total += entry.count * priceOf(entry.price);
    sign = sign || entry.price.replace(/[0-9.,\s]/g, "");
    const row = document.createElement("div");
    row.className = "line";
    const label = document.createElement("span");
    label.textContent = entry.count + " × " + name;
    const less = document.createElement("button");
    less.type = "button";
    less.textContent = "−";
    less.addEventListener("click", () => {
      entry.count -= 1;
      if (entry.count < 1) cart.delete(name);
      drawCart();
    });
    const more = document.createElement("button");
    more.type = "button";
    more.textContent = "+";
    more.addEventListener("click", () => {
      entry.count += 1;
      drawCart();
    });
    row.append(label, less, more);
    lines.append(row);
  });
  if (openCart) openCart.querySelector("b").textContent = count;
  document.getElementById("total").textContent = count ? page.total + ": " + total.toFixed(2) + " " + sign : page.empty;
}

document.querySelectorAll("[data-add]").forEach((button) => {
  button.addEventListener("click", () => {
    const name = button.dataset.add;
    const entry = cart.get(name) || { count: 0, price: button.dataset.price };
    entry.count += 1;
    cart.set(name, entry);
    drawCart();
    drawer.hidden = false;
  });
});

document.querySelectorAll("[data-ask]").forEach((button) => {
  button.addEventListener("click", () => {
    document.getElementById("message").value = button.dataset.ask + ": ";
    document.getElementById("form-note").textContent = button.dataset.ask;
    document.getElementById("contact").scrollIntoView();
    document.getElementById("message").focus();
  });
});

document.querySelectorAll("[data-panel]").forEach((button) => {
  button.addEventListener("click", () => {
    const panel = document.getElementById(button.dataset.panel);
    panel.hidden = !panel.hidden;
    button.setAttribute("aria-expanded", String(!panel.hidden));
  });
});

if (openCart) {
  openCart.addEventListener("click", () => {
    drawCart();
    drawer.hidden = !drawer.hidden;
  });
  document.getElementById("close").addEventListener("click", () => {
    drawer.hidden = true;
  });
  document.getElementById("checkout").addEventListener("click", () => {
    if (!cart.size) {
      document.getElementById("cart-note").textContent = page.empty;
      return;
    }
    cart.clear();
    drawCart();
    document.getElementById("cart-note").textContent = page.thanks;
  });
}

const menu = document.getElementById("menu");
menu.addEventListener("click", () => {
  document.querySelector("nav").classList.toggle("open");
});

document.getElementById("form").addEventListener("submit", (event) => {
  event.preventDefault();
  const form = event.target;
  const note = document.getElementById("form-note");
  const missing = [...form.querySelectorAll("input, textarea")].some((box) => !box.value.trim());
  note.textContent = missing ? page.fill : page.sent;
  if (!missing) form.reset();
});
"##;

/// A part of the page written down as if it were something on offer.
fn is_a_part_of_the_site(name: &str) -> bool {
    let plain = crate::routing::normalize(name);
    const PARTS: &[&str] = &[
        "contact", "contact us", "contacto", "contactanos", "gallery", "galeria", "about", "about us", "sobre nosotros", "home", "inicio", "add more", "add more services",
        "more services", "mas servicios", "shop", "tienda", "menu", "blog", "faq", "services", "servicios", "testimonials", "testimonios",
    ];
    PARTS.contains(&plain.as_str())
}

/// An engine's note to itself in brackets, shown to customers: "Call Now:
/// (Invented Number) 555-PLUMB" (E2B, robot, 2026-10-31).
fn without_notes_to_self(form: &Value) -> Value {
    const NOTE: &[&str] = &["invent", "placeholder", "fake", "ficticio", "ficticia", "example", "ejemplo"];
    match form {
        Value::String(text) => {
            let mut kept = String::new();
            let mut rest = text.as_str();
            while let Some(open) = rest.find('(') {
                let Some(len) = rest[open..].find(')') else { break };
                let inside = rest[open..open + len].to_lowercase();
                kept.push_str(&rest[..open]);
                if !NOTE.iter().any(|word| inside.contains(word)) {
                    kept.push_str(&rest[open..=open + len]);
                }
                rest = &rest[open + len + 1..];
            }
            kept.push_str(rest);
            Value::String(kept.split_whitespace().collect::<Vec<_>>().join(" "))
        }
        Value::Array(list) => Value::Array(list.iter().map(without_notes_to_self).collect()),
        Value::Object(fields) => Value::Object(fields.iter().map(|(key, value)| (key.clone(), without_notes_to_self(value))).collect()),
        other => other.clone(),
    }
}

/// The price of nothing, on a site where other things have prices: "Portfolio
/// Grid, 0" and "Contact Form, 0" came with an Add to cart (E2B, robot, 2026-10-31).
/// A free thing that says so stays.
fn costs_nothing_for_no_reason(item: &Value) -> bool {
    let said = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or("").to_lowercase();
    let zero = {
        let price = said("price");
        price.chars().any(|c| c.is_ascii_digit()) && !price.chars().any(|c| ('1'..='9').contains(&c))
    };
    zero && !["free", "gratis", "gratuit"].iter().any(|word| said("name").contains(word) || said("detail").contains(word))
}

/// A colour with no partner: pictures in a neutral grey behind black or grey, as
/// "black and white, very minimal" came with a blue picture background (robot, 2026-10-31).
fn neutral_partner(colours: &[&'static str]) -> Option<&'static str> {
    (colours.len() == 1 && matches!(colours[0], "#111111" | "#5f6670")).then_some("#d4d4d4")
}

/// The three files of a site, or None when the form does not read.
pub fn render(form: &Value, request: &str) -> Option<Vec<(String, String)>> {
    let form = &without_notes_to_self(form);
    let raw_name = form.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
    // The app's own name is no name for someone's business: a coffee roaster's shop came out as
    // "GreenCube" in its header and footer, "The Alchemist's Bean" in its text (robot B05,
    // 17 Nov). The name the page's own text gives wins, else one is made up as for any placeholder.
    let ours = crate::routing::normalize(&raw_name).replace(' ', "") == "greencube" && !crate::routing::normalize(request).replace(' ', "").contains("greencube");
    let from_text = if ours { name_in_text(form) } else { None };
    let placeholder = is_placeholder_name(&raw_name) || ours;
    let shown_name = match &from_text {
        Some(name) => name.as_str(),
        None if placeholder => invented_name(request),
        None => raw_name.as_str(),
    };
    let text = |key: &str| {
        let written = form.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
        if placeholder && !raw_name.is_empty() { written.replace(&raw_name, shown_name) } else { written }
    };
    let known = labels_known(request);
    let label = |key: &str| {
        let at = LABEL_KEYS.iter().position(|k| *k == key).unwrap_or(0);
        known
            .map(|words| escape(words[at]))
            .or_else(|| form.get("labels").and_then(|labels| labels.get(key)).and_then(Value::as_str).filter(|word| word.chars().any(char::is_alphabetic)).map(escape))
            .unwrap_or_else(|| escape(ENGLISH[at]))
    };
    let priced = |item: &&Value| item.get("price").and_then(Value::as_str).is_some_and(|price| price.chars().any(|c| c.is_ascii_digit()));
    // What a panel button is called is not also for sale: "See Prices", 0.
    let panel_buttons: Vec<String> = form
        .get("panels")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(|panel| panel.get("button").and_then(Value::as_str)).map(|word| word.trim().to_lowercase()).collect())
        .unwrap_or_default();
    let items: Vec<&Value> = form.get("items")?.as_array()?.iter().filter(|item| item.get("name").and_then(Value::as_str).is_some_and(|name| !name.trim().is_empty() && !is_a_part_of_the_site(name) && !panel_buttons.contains(&name.trim().to_lowercase()))).collect();
    let really_priced = items.iter().filter(|item| priced(item) && !costs_nothing_for_no_reason(item)).count();
    let items: Vec<&Value> = items.into_iter().filter(|item| really_priced == 0 || !costs_nothing_for_no_reason(item)).collect();
    if items.is_empty() || text("tagline").is_empty() {
        return None;
    }
    let name = escape(shown_name);
    let look_chosen = if text("style").is_empty() { look_for(request) } else { look(&text("style")) };
    let colours = named_colours(request);
    let accent = colours.first().copied().unwrap_or(look_chosen.accent);
    let second = colours.get(1).copied().or_else(|| neutral_partner(&colours)).unwrap_or(look_chosen.second);
    let sells = items.iter().any(priced);
    let emoji = |value: &Value| {
        value
            .get("emoji")
            .and_then(Value::as_str)
            .filter(|mark| mark.chars().next().is_some_and(|c| c as u32 >= 0x2600))
            .map(|mark| format!("<span aria-hidden=\"true\">{}</span>", escape(mark)))
            .unwrap_or_default()
    };

    let cards: String = items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let field = |key: &str| item.get(key).and_then(Value::as_str).map(escape).unwrap_or_default();
            let price = field("price");
            let has_price = price.chars().any(|c| c.is_ascii_digit());
            let action = if has_price {
                format!(r#"<p class="price">{price}</p><button class="btn" type="button" data-add="{0}" data-price="{price}">{1}</button>"#, field("name"), label("add"))
            } else {
                format!(r#"<button class="btn quiet" type="button" data-ask="{0}">{1}</button>"#, field("name"), label("ask"))
            };
            format!(
                "      <article class=\"item\"><div class=\"art a{}\">{}</div><div class=\"body\"><h3>{}</h3><p>{}</p>{action}</div></article>\n",
                at % 6,
                emoji(item),
                field("name"),
                escape(&without_its_price(item.get("detail").and_then(Value::as_str).unwrap_or(""))),
            )
        })
        .collect();

    let panels: Vec<(String, String)> = form
        .get("panels")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|panel| {
                    let button = panel.get("button")?.as_str()?;
                    let body = panel.get("text")?.as_str()?;
                    (!button.trim().is_empty() && !body.trim().is_empty()).then(|| (escape(button), escape(body)))
                })
                .collect()
        })
        .unwrap_or_default();
    let panel_html = if panels.is_empty() {
        String::new()
    } else {
        let buttons: String = panels
            .iter()
            .enumerate()
            .map(|(at, (button, _))| format!(r#"<button class="btn quiet" type="button" data-panel="panel{at}" aria-expanded="false">{button}</button>"#))
            .collect();
        let bodies: String = panels
            .iter()
            .enumerate()
            .map(|(at, (_, body))| format!(r#"<div class="panel" id="panel{at}" hidden>{body}</div>"#))
            .collect();
        format!("<div class=\"panels\">{buttons}{bodies}</div>")
    };

    let cart_button = if sells {
        format!(r#"<button class="cart-open" id="cart-open" type="button">{}<b>0</b></button>"#, label("cart"))
    } else {
        String::new()
    };
    let drawer = if sells {
        format!(
            r#"<aside class="drawer" id="drawer" hidden>
  <div class="drawer-head"><h3>{cart}</h3><button class="close" id="close" type="button">×</button></div>
  <div id="lines"></div>
  <p class="total" id="total">{empty}</p>
  <button class="btn" id="checkout" type="button">{checkout}</button>
  <p class="note" id="cart-note"></p>
</aside>
"#,
            cart = label("cart"),
            empty = label("empty"),
            checkout = label("checkout"),
        )
    } else {
        // The script looks these up by name whichever kind of site this is.
        r#"<aside class="drawer" id="drawer" hidden><div id="lines"></div><p id="total"></p><p id="cart-note"></p></aside>
"#
        .to_string()
    };
    let lang = if crate::commands::reads_as_spanish(request) { "es" } else { "en" };
    let story_id = "story";
    let index = format!(
        r##"<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
{MARK}
<title>{name}</title>
<link rel="stylesheet" href="style.css">
</head>
<body class="s-{look_id}" data-total="{total}" data-empty="{empty}" data-thanks="{thanks}" data-sent="{sent}" data-fill="{fill}">
<header class="bar"><div class="wrap">
  <a class="logo" href="#top">{name}</a>
  <nav>
    <a href="#items">{items_title}</a>
    <a href="#{story_id}">{story_title}</a>
    <a href="#contact">{contact}</a>
  </nav>
  {cart_button}
  <button class="menu" id="menu" type="button" aria-label="Menu">≡</button>
</div></header>
<main id="top">
<section class="hero"><div class="wrap">
  <div>
    <h1>{tagline}</h1>
    <p>{intro}</p>
    <a class="btn" href="#items">{hero_button}</a>
  </div>
  <div class="art a0" role="img" aria-label="{name}">{hero_emoji}</div>
</div></section>
<section class="part" id="items"><div class="wrap">
  <h2>{items_title}</h2>
  <div class="grid">
{cards}  </div>
</div></section>
<section class="part story" id="{story_id}"><div class="wrap">
  <h2>{story_title}</h2>
  <p>{story}</p>
  {panel_html}
</div></section>
<section class="part contact" id="contact"><div class="wrap">
  <h2>{contact}</h2>
  <form id="form" novalidate>
    <label>{your_name}<input name="name" autocomplete="name"></label>
    <label>{email}<input name="email" type="email" autocomplete="email"></label>
    <label>{message}<textarea id="message" name="message"></textarea></label>
    <button class="btn" type="submit">{send}</button>
    <p class="note" id="form-note"></p>
  </form>
</div></section>
</main>
<footer><div class="wrap">© {name}</div></footer>
{drawer}<script src="script.js"></script>
</body>
</html>
"##,
        look_id = look_chosen.id,
        hero_emoji = emoji(form),
        total = label("total"),
        empty = label("empty"),
        thanks = label("thanks"),
        sent = label("sent"),
        fill = label("fill"),
        items_title = escape(&text("items_title")),
        story_title = escape(&text("story_title")),
        contact = label("contact"),
        tagline = escape(&text("tagline")),
        intro = escape(&finished_sentences(&text("intro"))),
        hero_button = escape(&text("hero_button")),
        story = escape(&finished_sentences(&text("story"))),
        your_name = label("your_name"),
        email = label("email"),
        message = label("message"),
        send = label("send"),
    );
    let style = format!("{}\n{CSS}", root_rule(look_chosen, accent, second, 1.0, 1.0, 1.0, 1.0));
    Some(vec![
        ("index.html".to_string(), index),
        ("style.css".to_string(), style),
        ("script.js".to_string(), SCRIPT.to_string()),
    ])
}

/// What is kept beside the page so a change to its words can fill the form again:
/// the request it was first asked with, and the form.
pub const FORM_FILE: &str = "site.json";

pub fn kept_form(request: &str, form: &Value) -> String {
    serde_json::to_string_pretty(&serde_json::json!({ "request": request, "form": form })).unwrap_or_default()
}

/// The form behind a page, if the page is still what that form draws: a change
/// the file-by-file way would be lost by drawing again, so it ends this route.
pub fn form_behind(index: &str, kept: &str) -> Option<(String, Value)> {
    if !index.contains(MARK) {
        return None;
    }
    let kept: Value = serde_json::from_str(kept).ok()?;
    let request = kept.get("request")?.as_str()?.to_string();
    let mut form = kept.get("form")?.clone();
    let look_now = LOOKS.iter().find(|look| index.contains(&format!("class=\"s-{}\"", look.id)))?;
    form["style"] = look_now.id.into();
    let drawn = render(&form, &request)?;
    (drawn.first()?.1 == index).then_some((request, form))
}

/// A change that needs a part the form has no place for goes the long way.
pub fn fits_the_form(change: &str) -> bool {
    const NEW_PARTS: &[&str] = &[
        "section", "seccion", "page", "pages", "pagina", "paginas", "gallery", "galeria", "map", "mapa", "video", "login", "animation", "animacion", "slider", "carousel",
        "carrusel", "countdown", "newsletter", "search", "buscador", "calendar", "calendario", "booking", "reservas", "script", "code", "codigo", "css", "html", "font", "fuente",
    ];
    let plain = crate::routing::normalize(change);
    !plain.split_whitespace().any(|word| NEW_PARTS.contains(&word))
}

pub fn change_prompt(change: &str, form: &Value) -> String {
    let mut content = form.clone();
    if let Some(fields) = content.as_object_mut() {
        fields.remove("labels");
    }
    format!(
        "This website's content:\n{content}\n\nChange asked for: {change}\n\n\
         Fill in the form again with that change made and everything else exactly as it is, in the same language."
    )
}

/// A thing still there keeps its price unless a new one was written: E2B filled the
/// form again and the avocado toast came back with none (robot, 2026-10-31).
pub fn prices_kept(new_form: &mut Value, old_form: &Value) {
    let Some(old) = old_form.get("items").and_then(Value::as_array) else { return };
    let Some(items) = new_form.get_mut("items").and_then(Value::as_array_mut) else { return };
    for item in items {
        let empty = item.get("price").and_then(Value::as_str).is_none_or(|price| price.trim().is_empty());
        if !empty {
            continue;
        }
        let name = item.get("name").and_then(Value::as_str).map(str::trim).unwrap_or("").to_lowercase();
        let before = old.iter().find(|was| was.get("name").and_then(Value::as_str).is_some_and(|n| n.trim().to_lowercase() == name));
        if let Some(price) = before.and_then(|was| was.get("price")).filter(|p| p.as_str().is_some_and(|p| !p.is_empty())) {
            item["price"] = price.clone();
        }
    }
}

/// The first request's form, with room for items added or taken away.
pub fn change_grammar(request: &str) -> String {
    let asked = form_grammar(request);
    let at = asked.find("(\",\" item){").map(|at| at + "(\",\" item)".len());
    match at.and_then(|at| asked[at..].find('}').map(|len| (at, at + len + 1))) {
        Some((from, to)) => format!("{}{{0,15}}{}", &asked[..from], &asked[to..]),
        None => asked,
    }
}

/// A change to the look alone, done here: no engine, no minute of waiting, and no
/// chance of it damaging the page. `files` are the site's index.html and style.css;
/// returns the ones that changed, or None when this needs the engine.
pub fn restyled(request: &str, index: &str, css: &str) -> Option<Vec<(String, String)>> {
    if !index.contains(MARK) {
        return None;
    }
    let plain = crate::routing::normalize(request);
    let words: Vec<&str> = plain.split_whitespace().collect();
    if words.len() > 10 {
        return None;
    }
    let has = |list: &[&str]| list.iter().any(|word| words.contains(word));
    let (first, rest) = css.split_once('\n')?;
    let var = |name: &str| -> Option<String> {
        let from = first.find(&format!("--{name}:"))? + name.len() + 3;
        let len = first[from..].find([';', '}'])?;
        Some(first[from..from + len].to_string())
    };
    let scale_of = |name: &str| var(name).and_then(|value| value.parse::<f64>().ok()).unwrap_or(1.0);
    let current_id = LOOKS.iter().find(|look| index.contains(&format!("class=\"s-{}\"", look.id))).map_or("atelier", |look| look.id);
    let mut look_now = look(current_id);
    let mut accent = var("accent").unwrap_or_else(|| look_now.accent.to_string());
    let mut second = var("second").unwrap_or_else(|| look_now.second.to_string());
    let (mut scale, mut title, mut button, mut picture) = (scale_of("scale"), scale_of("title"), scale_of("button"), scale_of("picture"));
    let mut next_index = index.to_string();

    const ANOTHER: &[&str] = &["style", "estilo", "look", "design", "diseno", "theme", "tema"];
    let asks_change = has(&["change", "switch", "other", "another", "different", "cambia", "cambiar", "otro", "otra", "diferente", "try", "prueba"]);
    let wants_dark = has(&["dark", "darker", "oscuro", "oscura", "night", "noche"]);
    let wants_light = has(&["light", "lighter", "claro", "clara", "bright", "brighter", "fun", "cheerful", "colorful", "colourful", "alegre", "alegres", "colorido", "colorida", "luminoso", "luminosa"]);
    let bigger = has(&["bigger", "larger", "big", "large", "huge", "giant", "grande", "grandes", "enorme", "enormes", "gigante", "agranda", "aumenta", "enlarge"]);
    let smaller = has(&["smaller", "small", "pequeno", "pequena", "pequenos", "pequenas", "reduce", "reducir", "chico", "chica", "tiny"]);
    let mut changed = false;

    let colours = named_colours(request);
    let colours_asked = !colours.is_empty() && (asks_change || has(&["make", "hazlo", "hazla", "ponlo", "ponla", "pon", "use", "usa", "quiero", "want", "color", "colour", "colors", "colours", "colores", "con", "with"]));
    if has(ANOTHER) && asks_change && colours.is_empty() {
        let at = LOOKS.iter().position(|look| look.id == current_id).unwrap_or(0);
        look_now = &LOOKS[(at + 1) % LOOKS.len()];
        accent = look_now.accent.to_string();
        second = look_now.second.to_string();
        changed = true;
    }
    if wants_dark && !wants_light && current_id != "noir" {
        look_now = look("noir");
        accent = look_now.accent.to_string();
        second = look_now.second.to_string();
        changed = true;
    } else if wants_light && !wants_dark && current_id == "noir" {
        look_now = look("bloom");
        accent = look_now.accent.to_string();
        second = look_now.second.to_string();
        changed = true;
    }
    let look_said = (!wants_dark && !wants_light).then(|| look_named(&words)).flatten();
    if let Some(said) = look_said.filter(|said| said.id != current_id && !bigger && !smaller) {
        look_now = said;
        accent = said.accent.to_string();
        second = said.second.to_string();
        changed = true;
    }
    if colours_asked {
        accent = colours[0].to_string();
        if let Some(other) = colours.get(1).copied().or_else(|| neutral_partner(&colours)) {
            second = other.to_string();
        }
        changed = true;
    }
    if !changed && bigger != smaller {
        let step = if bigger { 1.15 } else { 1.0 / 1.15 };
        let clamp = |value: f64| value.clamp(0.6, 2.2);
        const TITLE: &[&str] = &["title", "titles", "heading", "headings", "headline", "titulo", "titulos"];
        const BUTTON: &[&str] = &["button", "buttons", "boton", "botones"];
        const PICTURE: &[&str] = &["picture", "pictures", "image", "images", "photo", "photos", "imagen", "imagenes", "foto", "fotos"];
        const TEXT: &[&str] = &["text", "font", "letters", "letter", "texto", "letra", "letras", "fuente"];
        const OTHER_THING: &[&str] = &["cart", "carrito", "menu", "logo", "footer", "form", "formulario", "price", "prices", "precio", "precios", "card", "cards", "section", "seccion", "hero", "header"];
        let named = has(TITLE) || has(BUTTON) || has(PICTURE) || has(TEXT);
        if has(OTHER_THING) && !named {
            return None;
        }
        if has(TITLE) {
            title = clamp(title * step);
        }
        if has(BUTTON) {
            button = clamp(button * step);
        }
        if has(PICTURE) {
            picture = clamp(picture * step);
        }
        if has(TEXT) || (!named && (has(&["it", "everything", "todo", "hazlo", "page", "pagina"]) || words.len() <= 3)) {
            scale = clamp(scale * step);
        } else if !named {
            return None;
        }
        changed = true;
    }
    if !changed {
        return None;
    }
    if look_now.id != current_id {
        next_index = index.replacen(&format!("class=\"s-{current_id}\""), &format!("class=\"s-{}\"", look_now.id), 1);
    }
    let next_css = format!("{}\n{rest}", root_rule(look_now, &accent, &second, scale, title, button, picture));
    let mut files = vec![("style.css".to_string(), next_css)];
    if next_index != index {
        files.push(("index.html".to_string(), next_index));
    }
    Some(files)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_apps_own_name_is_never_the_business_name() {
        let form = serde_json::json!({"name": "GreenCube", "about": "Welcome to The Alchemist's Bean, where every roast is crafted."});
        assert_eq!(super::name_in_text(&form).as_deref(), Some("The Alchemist's Bean"));
        let plain = serde_json::json!({"name": "GreenCube", "about": "We roast coffee in small batches."});
        assert_eq!(super::name_in_text(&plain), None);
    }

    use serde_json::json;
    use super::*;

    fn form() -> Value {
        serde_json::json!({
            "name": "Miga", "style": "grove", "tagline": "Pan de <verdad>", "intro": "Intro", "hero_button": "Ver",
            "items_title": "Carta", "items": [
                {"name": "Hogaza", "detail": "Masa madre", "price": "4,50 €"},
                {"name": "Baguette", "detail": "Crujiente", "price": ""}
            ],
            "story_title": "Historia", "story": "Desde 1990",
            "panels": [{"button": "Horario", "text": "De 8 a 14"}],
            "labels": {"add": "Añadir", "cart": "Cesta", "total": "Total", "empty": "Vacía", "checkout": "Pagar", "thanks": "Gracias",
                "ask": "Preguntar", "contact": "Contacto", "your_name": "Nombre", "email": "Correo", "message": "Mensaje", "send": "Enviar", "sent": "Enviado", "fill": "Rellena"}
        })
    }

    #[test]
    fn a_website_request_is_told_from_an_app() {
        for yes in ["make a website for my clothing brand", "A one-page website for a small bakery called Miga", "hazme una pagina web para mi peluqueria", "landing page for my gym", "portfolio for a photographer"] {
            assert!(asks_for_a_website(yes), "{yes}");
        }
        assert!(asks_for_a_website("Make a website for Joe's Plumbing. We fix leaks, drains and water heaters"));
        assert!(asks_for_a_website("una web para contar todo sobre mi tienda, next to the beach"));
        for no in ["A calendar app with buttons", "make a website with a login and a database", "build a react website", "write a python thing", "a game for the web"] {
            assert!(!asks_for_a_website(no), "{no}");
        }
    }

    #[test]
    fn the_count_asked_for_is_the_count_of_items() {
        assert_eq!(items_asked("a menu section with 4 breads and two buttons"), Some(4));
        assert_eq!(items_asked("una tienda con ocho camisetas"), Some(8));
        assert_eq!(items_asked("website with 3 pages"), None);
        assert_eq!(items_asked("make a website for my clothing brand"), None);
    }

    #[test]
    fn the_page_has_what_the_script_looks_for_and_nothing_unescaped() {
        let files = render(&form(), "pagina de la panaderia").unwrap();
        let page = &files[0].1;
        assert!(page.contains("Pan de &lt;verdad&gt;"));
        assert!(page.contains(r#"data-add="Hogaza""#));
        assert!(page.contains(r#"data-ask="Baguette""#));
        assert!(page.contains(r#"data-panel="panel0""#));
        for id in ["id=\"drawer\"", "id=\"lines\"", "id=\"total\"", "id=\"cart-note\"", "id=\"menu\"", "id=\"form\"", "id=\"form-note\"", "id=\"message\"", "id=\"contact\""] {
            assert!(page.contains(id), "{id}");
        }
        assert!(page.contains("class=\"s-grove\""));
    }

    #[test]
    fn a_site_that_sells_nothing_still_has_what_the_script_needs() {
        let mut no_prices = form();
        for item in no_prices["items"].as_array_mut().unwrap() {
            item["price"] = "".into();
        }
        let page = &render(&no_prices, "site").unwrap()[0].1;
        assert!(!page.contains("id=\"cart-open\""));
        for id in ["id=\"drawer\"", "id=\"lines\"", "id=\"total\"", "id=\"cart-note\""] {
            assert!(page.contains(id), "{id}");
        }
    }

    #[test]
    fn filler_is_not_on_sale_and_labels_are_never_commas() {
        let mut filler = form();
        filler["items"] = serde_json::json!([
            {"name": "Bath", "detail": "A bath", "price": "30", "emoji": "🛁"},
            {"name": "Gallery", "detail": "Pictures", "price": ""},
            {"name": "Teeth brushing", "detail": "Clean teeth", "price": ""}
        ]);
        filler["labels"] = serde_json::json!({"add": ",", "contact": ","});
        filler["emoji"] = "©".into();
        let page = &render(&filler, "i need a website for my dog grooming").unwrap()[0].1;
        assert!(!page.contains("©</span>"), "a mark is not a picture");
        assert!(page.contains("Add to cart") && page.contains(">Contact<"));
        assert!(!page.contains("Gallery"));
        assert!(page.contains("Teeth brushing"), "a real thing with no price stays");
        assert!(page.contains("🛁"));
        let spanish = &render(&filler, "necesito una pagina web para mi peluqueria canina").unwrap()[0].1;
        assert!(spanish.contains("Añadir a la cesta"));
    }

    #[test]
    fn a_made_up_placeholder_name_is_not_kept() {
        let mut named = form();
        named["name"] = "BrandName".into();
        let page = &render(&named, "make a website for my clothing brand").unwrap()[0].1;
        assert!(!page.contains("BrandName"));
    }

    #[test]
    fn colour_and_size_change_without_the_engine() {
        let files = render(&form(), "site").unwrap();
        let (page, css) = (&files[0].1, &files[1].1);
        let blue = restyled("switch the colour to blue", page, css).unwrap();
        assert!(blue[0].1.lines().next().unwrap().contains("--accent:#1f5fd6"));
        let bigger = restyled("make the title bigger", page, css).unwrap();
        assert!(bigger[0].1.lines().next().unwrap().contains("--title:1.15"));
        let smaller = restyled("texto mas pequeno", page, css).unwrap();
        assert!(smaller[0].1.lines().next().unwrap().contains("--scale:0.87"));
        let dark = restyled("make it dark", page, css).unwrap();
        assert!(dark[1].1.contains("class=\"s-noir\""));
        let other = restyled("otro estilo", page, css).unwrap();
        assert!(other.iter().any(|(name, _)| name == "index.html"));
        let both = restyled("make the titles and buttons bigger", page, css).unwrap();
        let first = both[0].1.lines().next().unwrap();
        assert!(first.contains("--title:1.15") && first.contains("--button:1.15"));
        let noir = restyled("make it dark", page, css).unwrap();
        let noir_page = &noir[1].1;
        let bright = restyled("make it bright and fun with yellow and teal colors", noir_page, &noir[0].1).unwrap();
        assert!(bright[1].1.contains("class=\"s-bloom\""));
        let first = bright[0].1.lines().next().unwrap();
        assert!(first.contains("--accent:#f2b807") && first.contains("--second:#0f8b8d"), "{first}");
        assert!(restyled("add a gallery section", page, css).is_none());
        assert!(restyled("make the cart bigger", page, css).is_none());
        assert!(restyled("switch the colour to blue", "<html>not ours</html>", css).is_none());
    }

    #[test]
    fn a_page_is_drawn_again_only_while_it_is_what_the_form_draws() {
        let files = render(&form(), "pagina de la panaderia").unwrap();
        let kept = kept_form("pagina de la panaderia", &form());
        assert!(form_behind(&files[0].1, &kept).is_some());
        let dark = restyled("make it dark", &files[0].1, &files[1].1).unwrap();
        assert!(form_behind(&dark[1].1, &kept).is_some(), "a look change keeps the form");
        let edited = files[0].1.replace("</main>", "<p>By hand</p></main>");
        assert!(form_behind(&edited, &kept).is_none());
        assert!(fits_the_form("add a new service: teeth brushing for 15"));
        assert!(fits_the_form("cambia el precio del corte a 20"));
        assert!(!fits_the_form("add a gallery section"));
        assert!(change_grammar("a website").contains(r#"("," item){0,15}"#));
        assert!(change_grammar("a website with 4 breads").contains(r#"("," item){0,15}"#));
    }

    #[test]
    fn the_look_follows_the_business_and_changes_when_asked() {
        assert_eq!(look_for("a website for my jewelry shop").id, "noir");
        assert_eq!(look_for("pagina web para mi peluqueria canina").id, "bloom");
        assert_eq!(look_for("web page for Lantern Cafe").id, "atelier");
        assert_eq!(look_for("site for my law firm lawyer").id, "studio");
        let files = render(&form(), "site").unwrap();
        let warm = restyled("i want it warm, cream and wood look", &files[0].1, &files[1].1).unwrap();
        assert!(warm.iter().any(|(name, page)| name == "index.html" && page.contains("class=\"s-atelier\"")));
        let huge = restyled("make the menu title huge", &files[0].1, &files[1].1).unwrap();
        assert!(huge[0].1.lines().next().unwrap().contains("--title:1.15"));
    }

    #[test]
    fn a_cut_sentence_goes_and_a_shop_has_prices() {
        assert_eq!(finished_sentences("We make clothes. We set the *v"), "We make clothes.");
        assert_eq!(finished_sentences("A *real* line."), "A real line.");
        assert_eq!(finished_sentences("no full stop at all"), "no full stop at all");
        assert_eq!(without_its_price("Soft velvet jacket. Limited stock. Price: $149"), "Soft velvet jacket. Limited stock.");
        assert_eq!(without_notes_to_self(&json!({"a": ["Call Now: (Invented Number) 555-PLUMB", "Pan (de masa madre)"]})), json!({"a": ["Call Now: 555-PLUMB", "Pan (de masa madre)"]}));
        assert!(costs_nothing_for_no_reason(&json!({"name": "Portfolio Grid", "price": "0"})));
        assert!(costs_nothing_for_no_reason(&json!({"name": "Contact Form", "price": "$0.00"})));
        assert!(!costs_nothing_for_no_reason(&json!({"name": "Free consultation", "price": "0"})));
        assert!(!costs_nothing_for_no_reason(&json!({"name": "Wedding", "price": "1500"})));
        assert!(!costs_nothing_for_no_reason(&json!({"name": "Talk", "price": ""})));
        assert_eq!(neutral_partner(&["#111111"]), Some("#d4d4d4"));
        assert_eq!(neutral_partner(&["#1f5fd6"]), None);
        assert_eq!(without_its_price("Durable cotton tee. Available in Grey and Deep-"), "Durable cotton tee.");
        assert!(sells_things("make a website for my clothing brand"));
        assert!(!sells_things("a website for my law firm"));
        assert!(!sells_things("landing page for my yoga classes, no prices just a book a call button"));
        let price_rule = |request: &str| form_grammar(request).lines().find(|line| line.starts_with("price ::=")).unwrap().to_string();
        assert!(!price_rule("a website for my clothing brand").contains(")?"));
        assert!(!price_rule("landing page, no prices please").contains("0-9"));
        assert!(price_rule("a website for my law firm").contains(")?"));
    }

    #[test]
    fn a_price_is_not_lost_in_a_change() {
        let old = serde_json::json!({"items":[{"name":"Toast","price":"8"},{"name":"Tea","price":"3"}]});
        let mut new = serde_json::json!({"items":[{"name":"toast ","price":""},{"name":"Tea","price":"4"},{"name":"Soup","price":""}]});
        prices_kept(&mut new, &old);
        assert_eq!(new["items"][0]["price"], "8");
        assert_eq!(new["items"][1]["price"], "4");
        assert_eq!(new["items"][2]["price"], "");
    }

    #[test]
    fn button_text_stays_readable_on_any_colour() {
        assert_eq!(ink_on("#f2b807"), "#111111");
        assert_eq!(ink_on("#111111"), "#ffffff");
    }

    #[test]
    fn the_grammar_asks_for_the_right_number_of_items() {
        assert!(form_grammar("4 breads").contains(r#"("," item){3}"#));
        assert!(form_grammar("a site").contains(r#"("," item){1,5}"#));
        assert!(!form_grammar("a website for my gym").contains("panels ::= (panel") || form_grammar("a website for my gym").contains("root"));
        assert!(!form_grammar("a website for my gym").contains(r#"\"labels\""#));
        assert!(form_grammar("eine webseite fuer mein cafe").contains(r#"\"labels\""#));
        assert!(form_grammar("a website for my bakery with two buttons").contains(r#"\"panels\""#));
        assert!(!form_grammar("a website for my gym").contains(r#"\"panels\""#));
    }
}
