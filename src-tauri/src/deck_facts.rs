//! With Online on, a deck on a topic is built from that topic's Wikipedia
//! article in the person's language, not from what the engine remembers.
//!
//! Hector's deck "Volcanes de Canarias" (11-09) had about seven wrong facts on a
//! school topic; decks never searched, even with Online on (logs). The article's
//! text is handed to the engine for that one message (names, dates, numbers),
//! and the deck says where its facts came from.

use crate::app_lang::{wiki_code, Lang};

const ASKING: &[&str] = &[
    "presentacion", "presentaciones", "presentation", "presentations", "slides", "slide", "diapositivas", "diapositiva", "diapos", "ppt",
    "powerpoint", "power", "point", "deck", "presentacio", "diapositives", "hazme", "haz", "hacer", "make", "me", "create", "crea", "creame",
    "una", "un", "a", "an", "the", "sobre", "about", "de", "del", "on", "of", "la", "el", "los", "las", "para", "for", "my", "mi", "class",
    "clase", "porfa", "please", "pls", "plz", "quiero", "i", "want", "need", "necesito", "con", "with", "fes", "fesme", "sur", "fais", "moi",
    "faz", "faca", "fammi", "su", "uber", "eine", "mach", "y",
    // German: "mach mir folien ueber den mars" looked up "Folien den Mars" (meaning set, 16 Nov).
    "folien", "folie", "prasentation", "praesentation", "vortrag", "referat", "ueber", "mir", "den", "bitte", "fuer", "and", "can", "you", "u", "puedes", "podrias", "do", "build", "short", "corta",
    "slideshow", "school", "colegio", "instituto", "cole", "tarea", "homework", "exposicion", "expo", "en", "in", "que", "q", "sea", "be",
    // Portuguese and the rest of a Spanish ask: "faz uns slides sobre o rio amazonas pra escola"
    // searched "o rio amazonas pra escola" and found a samba school (online decks, 14 Nov).
    "o", "os", "as", "uns", "umas", "pra", "escola", "aula", "trabalho", "haces", "hagas", "tengo", "nada", "ponerlo", "proyector", "projector",
    // What the place is, not its name: "sobre el poble d'Albarracín" found an aqueduct near it.
    "poble", "pueblo", "village", "town", "vila", "aldea", "d",
    // Italian: "Papa Leone XIV presentazione" was looked up as written (online decks, 17 Nov).
    "presentazione", "presentazioni", "diapositive", "xfa",
];

// Words that are about the talk, not its subject: "el jueves expongo en física sobre la
// energía nuclear, me preparas algo pa proyectar? unas seis" searched Wikipedia for all
// of it and found nothing (todo P1.6: only 1 deck in 3 used its article).
const AROUND: &[&str] = &[
    "algo", "something", "smth", "sth", "proyectar", "project", "show", "present", "presentar", "presento", "expongo", "expone", "exponer", "preparas", "prepara",
    "preparame", "prepare", "unas", "unos", "some", "around", "about", "seis", "cinco", "diez", "six", "five", "ten", "pa", "jueves", "lunes", "martes", "miercoles",
    "viernes", "monday", "tuesday", "wednesday", "thursday", "friday", "manana", "tomorrow", "el", "this", "next", "proximo", "semana", "week",
];

/// Words around a subject that are not the subject, in the engine's search query: "Gaudi per a
/// demà" found a clothes outlet, "23F explicación para clase de historia" the history of the
/// Basque Country (online decks, 15 Nov). School subjects and "information", "facts", "dates".
const NOT_THE_SUBJECT: &[&str] = &[
    "informacion", "info", "information", "datos", "dato", "reales", "real", "facts", "fact", "explicacion", "explanation", "explained", "uitleg", "erklarung",
    "dema", "per", "classe", "presentacio", "historia", "history", "geschichte", "histoire", "storia", "geschiedenis", "fisica", "physics", "physik", "geography",
    "geografia", "geographie", "biology", "biologia", "biologie", "ciencias", "science", "sciences", "jahreszahlen", "fechas", "dates", "anos", "years", "overview",
    "resumen", "summary", "basics", "intro", "introduction", "introduccion", "guide", "guia",
    // The occasion, not the subject: "Almagro el pueblo excursión" built a slide on what an
    // excursion is (online decks, 15 Nov).
    "excursion", "excursiones", "excursio", "trip", "viaje", "visita", "visit", "salida", "sortida", "uitstapje", "ausflug", "gita",
];

/// The engine's search query held to the person's own words: it picks the subject, it does
/// not add to it. Qwen turned "el 23F" into "23 Febrero 1946 Argentina", the 2025 blackout
/// into "apagão Portugal Espanha 2003" and Leo XIV into "Papa Leone XIV non esiste" (online
/// decks, 15 Nov). None when none of its words is in the message.
pub fn query_from_message(query: &str, message: &str) -> Option<String> {
    let said: Vec<String> = crate::routing::normalize(message).split_whitespace().map(str::to_string).collect();
    let kept: Vec<&str> = query
        .split_whitespace()
        .filter(|w| {
            let plain = crate::routing::normalize(w);
            !plain.is_empty() && plain.split_whitespace().all(|p| said.iter().any(|s| s == p))
        })
        .collect();
    (!kept.is_empty()).then(|| kept.join(" "))
}

/// The engine's search query without the words around its subject, when something is left.
pub fn query_without_asking(query: &str) -> String {
    let kept: Vec<&str> = query
        .split_whitespace()
        .filter(|w| {
            let plain = crate::routing::normalize(w);
            !plain.split_whitespace().all(|p| ASKING.contains(&p) || AROUND.contains(&p) || NOT_THE_SUBJECT.contains(&p))
        })
        .collect();
    // Without the marks around a word: "mercurio:" matched no page (meaning set, 16 Nov).
    let kept: Vec<&str> = kept.iter().map(|w| w.trim_matches(|c: char| ",.;:!?\"'«»“”()¿¡".contains(c))).filter(|w| !w.is_empty()).collect();
    if kept.is_empty() { query.trim().to_string() } else { kept.join(" ") }
}

/// The app's own topic when the engine's is not used: a long leftover with a code name in the
/// message is that name. "mi profe de historia quiere que expliquemos el 23F..." was looked up
/// as "profe historia quiere expliquemos 23f delante toda tu lo preparar proyectarlo" (Qwen,
/// robot 17 Nov).
pub fn topic_fallback(request: &str) -> String {
    let topic = topic_of(request);
    if topic.split_whitespace().count() <= 4 {
        return topic;
    }
    let codes: Vec<&str> = request
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| ",.;:!?\"'«»“”()¿¡".contains(c)))
        .filter(|w| is_code_name(w))
        .collect();
    match codes.as_slice() {
        [only] => only.to_string(),
        _ => topic,
    }
}

/// A deck asked "on all this", "con eso", "sobre todo esto": its topic is the chat's, not the
/// words. "make 6 slides on all this" looked up "all" and cited a grammar blog ("All vs. All
/// Of") as its source (robot, 19 Nov).
pub fn topic_points_back(request: &str) -> bool {
    const POINTERS: &[&str] = &[
        "all", "this", "that", "it", "these", "those", "everything", "stuff", "eso", "esto", "todo", "lo", "anterior", "antes", "ello", "aixo", "tot", "cela", "ca",
        "tout", "isso", "tudo", "questo", "tutto",
    ];
    // Words that only join pointers: "all of this", "lo de antes", "what we talked about".
    const JOINERS: &[&str] = &["of", "en", "in", "on", "with", "con", "de", "the", "la", "el", "about", "sobre", "we", "talked", "said", "you", "que", "hemos", "hablado", "what", "has", "dicho"];
    // What the slides should hold, not what they are about: "make 4 slides with the source on each
    // one" was looked up as "Source" (a compiler article; round-1 set O13, 20 Nov).
    const FORMAT: &[&str] = &[
        "each", "one", "every", "cada", "una", "uno", "source", "sources", "fuente", "fuentes", "font", "fonts", "picture", "pictures", "image", "images", "imagen", "imagenes",
        "foto", "fotos", "photo", "photos", "title", "titles", "titulo", "titulos", "link", "links", "enlace", "enlaces",
    ];
    let topic = topic_of(request);
    let words: Vec<&str> = topic.split_whitespace().collect();
    let points = words.iter().all(|w| POINTERS.contains(w) || JOINERS.contains(w) || FORMAT.contains(w)) && (words.is_empty() || words.iter().any(|w| POINTERS.contains(w) || FORMAT.contains(w)));
    // And nothing else named in the whole message: "una presentacion sobre todo lo que sabes de
    // los volcanes" is about volcanoes, though its topic reads "todo lo".
    const DECK: &[&str] = &["make", "hazme", "haz", "fes", "crea", "create", "give", "dame", "monta", "montas", "slides", "slide", "diapositivas", "diapositiva", "diapositives", "diapos", "presentacion", "presentation", "presentacio", "deck", "powerpoint", "please", "porfa", "sisplau", "with", "this", "that", "about", "sobre", "para", "class", "clase"];
    let named_else = crate::routing::normalize(request).split_whitespace().any(|w| {
        w.chars().count() >= 4 && !w.chars().all(|c| c.is_ascii_digit()) && !ASKING.contains(&w) && !AROUND.contains(&w) && !POINTERS.contains(&w) && !JOINERS.contains(&w) && !DECK.contains(&w) && !FORMAT.contains(&w)
    });
    points && !named_else
}

/// The topic of a deck request: the request without the asking words.
pub fn topic_of(request: &str) -> String {
    // The subject is what follows "sobre / about / on / sur / su / über", up to the end of
    // that part of the sentence or a word that starts something else ("for my class").
    const MARKERS: &[&str] = &["sobre", "about", "on", "regarding", "acerca", "sur", "su", "uber", "over", "sobre o", "sobre a"];
    const ENDS: &[&str] = &["for", "para", "pa", "porfa", "please", "pls", "with", "con", "que", "q", "me", "to", "because", "porque", "por", "pour", "per", "fur", "avec"];
    for clause in request.split(|c: char| matches!(c, ',' | '.' | '?' | '!' | ';' | ':' | '\n' | '(' | ')')) {
        let words: Vec<String> = crate::routing::normalize(clause).split_whitespace().map(str::to_string).collect();
        let Some(at) = words.iter().position(|w| MARKERS.contains(&w.as_str())) else { continue };
        let subject: Vec<&str> = words[at + 1..]
            .iter()
            .map(String::as_str)
            .take_while(|w| !ENDS.contains(w))
            .filter(|w| !ASKING.contains(w) && !AROUND.contains(w) && !w.chars().all(|c| c.is_ascii_digit()))
            .collect();
        if !subject.is_empty() {
            return subject.join(" ");
        }
    }
    crate::routing::normalize(request)
        .split_whitespace()
        .filter(|w| !ASKING.contains(w) && !AROUND.contains(w) && !w.chars().all(|c| c.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Which meaning the person wants when the topic's own Wikipedia page is a list of meanings:
/// "a presentation on the river plate for geography, the actual river not the football team"
/// read an evangelical church and the club's X page, because "River Plate" is the name of a
/// river, a dozen clubs and an AC/DC album (online decks, 15 Nov). Entries with a word the person
/// ruled out go; the entry whose description shares the most words with what the person added
/// to the name wins (the list's order breaks ties). None when the page is not such a list or no
/// word of the person's points to an entry; the list itself is then never read as an article.
/// The engine picking by number was tried and dropped: Cube 4B took a Buenos Aires barrio for
/// "almagro el pueblo, que vamos de excursion" (a town in Spain) even when told to answer 0
/// unless the request says, and only guessed on bare names (meaning set + online decks, 16 Nov).
pub fn meaning_of(topic: &str, message: &str, lang: Lang) -> Option<String> {
    let name = topic.split_whitespace().filter(|w| !w.starts_with('-')).collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return None;
    }
    let code = wiki_code(lang);
    let client = crate::browser::search_client().ok()?;
    let mut url = reqwest::Url::parse(&format!("https://{code}.wikipedia.org/w/api.php")).ok()?;
    url.query_pairs_mut()
        .append_pair("action", "query")
        .append_pair("titles", &name)
        .append_pair("redirects", "1")
        .append_pair("prop", "pageprops|revisions")
        .append_pair("ppprop", "disambiguation")
        .append_pair("rvprop", "content")
        .append_pair("rvslots", "main")
        .append_pair("format", "json")
        .append_pair("formatversion", "2")
        .append_pair("utf8", "1");
    let (_, body) = crate::browser::fetch_raw_page(&client, url.as_str(), crate::browser::USER_AGENT_APP).ok()?;
    let data: serde_json::Value = serde_json::from_str(&body).ok()?;
    let page = data["query"]["pages"].get(0)?;
    page["pageprops"].get("disambiguation")?;
    let wikitext = page["revisions"][0]["slots"]["main"]["content"].as_str()?;
    let ruled_out = excluded_words(message);
    let entries = meanings_in(wikitext, &ruled_out);
    let chosen = meaning_by_words(&entries, &name, message, &ruled_out)?;
    log::info!("[deck] '{name}' has several meanings on Wikipedia; the message points to '{chosen}'");
    Some(chosen)
}

/// The entries of a list of meanings (wikitext "* [[Title]], description"), (title,
/// description), without those carrying a word the person ruled out; the first 15.
fn meanings_in(wikitext: &str, ruled_out: &[String]) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for line in wikitext.lines() {
        // Bold or italic names ("* '''[[Mercurio (planeta)]]''', el planeta...", es/ca/it).
        let line = line.trim_start_matches(['*', ':', ' ', '\'']);
        let Some(rest) = line.strip_prefix("[[") else { continue };
        let Some(close) = rest.find("]]") else { continue };
        let title = rest[..close].split('|').next().unwrap_or_default().trim().to_string();
        if title.is_empty() || title.contains(':') || entries.iter().any(|(t, _): &(String, String)| *t == title) {
            continue;
        }
        let description = rest[close + 2..].replace("[[", "").replace("]]", "").replace("''", "");
        let description = description.trim_start_matches([',', ' ', '\'', '–', '-', ':', ';']).trim().to_string();
        let whole = crate::routing::normalize(&format!("{title} {description}"));
        // "snake" rules out "snakes" too.
        if whole.split_whitespace().any(|w| ruled_out.iter().any(|r| w == r || w.strip_suffix('s') == Some(r.as_str()) || w.strip_suffix("es") == Some(r.as_str()))) {
            continue;
        }
        entries.push((title, description));
        if entries.len() == 15 {
            break;
        }
    }
    entries
}

/// The entry whose description shares the most words with what the person added to the name.
fn meaning_by_words(entries: &[(String, String)], name: &str, message: &str, ruled_out: &[String]) -> Option<String> {
    let name_plain = format!(" {} ", crate::routing::normalize(name));
    // The words the person added to the name: "the actual river" is a hint, the "river" of
    // "River Plate" is not.
    let said: Vec<String> = format!(" {} ", crate::routing::normalize(message))
        .replace(&name_plain, " ")
        .split_whitespace()
        .filter(|w| w.chars().count() >= 4 && !ASKING.contains(w) && !AROUND.contains(w) && !ruled_out.iter().any(|r| r == w))
        .map(str::to_string)
        .collect();
    let same = |a: &str, b: &str| a == b || (a.chars().count() >= 6 && b.chars().count() >= 6 && a.chars().take(5).eq(b.chars().take(5)));
    let mut best: Option<(usize, String)> = None;
    for (title, description) in entries {
        // The title says it too ("Java (lenguaje de programación)" for "aprendiendo a programar",
        // meaning set, 16 Nov); the topic's own name in either says nothing about which meaning
        // ("also known as River Plate Stadium").
        let described = format!(" {} ", crate::routing::normalize(&format!("{title} {description}"))).replace(&name_plain, " ");
        let words: Vec<&str> = described.split_whitespace().collect();
        let fits = said.iter().filter(|w| words.iter().any(|d| same(w, d))).count();
        if fits > 0 && best.as_ref().is_none_or(|(most, _)| fits > *most) {
            best = Some((fits, title.clone()));
        }
    }
    best.map(|(_, title)| title)
}

/// (article title, its address, its text cut to `max_chars`) for the topic, or
/// None when Wikipedia has nothing close or cannot be reached.
pub fn article_for(topic: &str, lang: Lang, max_chars: usize) -> Option<(String, String, String)> {
    // A long topic Wikipedia's search finds nothing for is tried again by its first words.
    article_for_exact(topic, lang, max_chars).or_else(|| {
        let words: Vec<&str> = topic.split_whitespace().collect();
        (words.len() > 3).then(|| article_for_exact(&words[..3].join(" "), lang, max_chars)).flatten()
    })
}

fn article_for_exact(topic: &str, lang: Lang, max_chars: usize) -> Option<(String, String, String)> {
    if topic.split_whitespace().count() == 0 {
        return None;
    }
    let code = wiki_code(lang);
    let client = crate::browser::search_client().ok()?;
    let hits = |query: &str| -> Vec<String> {
        let Ok(mut search) = reqwest::Url::parse(&format!("https://{code}.wikipedia.org/w/api.php")) else { return Vec::new() };
        search
            .query_pairs_mut()
            .append_pair("action", "query")
            .append_pair("list", "search")
            .append_pair("srsearch", query)
            .append_pair("srlimit", "5")
            .append_pair("format", "json")
            .append_pair("utf8", "1");
        let Ok((_, body)) = crate::browser::fetch_raw_page(&client, search.as_str(), crate::browser::USER_AGENT_APP) else { return Vec::new() };
        let found: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
        found["query"]["search"].as_array().map(|list| list.iter().filter_map(|hit| hit["title"].as_str().map(str::to_string)).collect()).unwrap_or_default()
    };
    let title = match exact_title(&client, code, topic) {
        Some(title) => title,
        // Typed without its accents: "diapositives gaudi" went to "Plaer" by redirect and then
        // to the Gaudí film awards by search, every run (online decks, 15-17 Nov). The spelling
        // the search's own titles use ("Gaudí") is tried as the exact page first.
        None => accented_spelling(topic, &hits(topic))
            .and_then(|accented| exact_title(&client, code, &accented))
            .map_or_else(|| searched_title(topic, &hits), Some)?,
    };
    read_article(&client, code, &title, max_chars)
}

/// The topic with each word written as the titles write it, when only accents differ: "Gaudi"
/// with "Premis Gaudí" among the titles gives "Gaudí". None when nothing changes.
fn accented_spelling(topic: &str, titles: &[String]) -> Option<String> {
    let mut changed = false;
    let words: Vec<String> = topic
        .split_whitespace()
        .map(|word| {
            if word.starts_with('-') {
                return word.to_string();
            }
            let plain = crate::routing::normalize(word);
            let found = titles
                .iter()
                .flat_map(|title| title.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',')))
                .find(|candidate| *candidate != word && !candidate.is_ascii() && crate::routing::normalize(candidate) == plain);
            match found {
                Some(spelled) => {
                    changed = true;
                    spelled.to_string()
                }
                None => word.to_string(),
            }
        })
        .collect();
    changed.then(|| words.join(" "))
}

/// The page Wikipedia files the topic under, when it is an article about it: the search's own
/// order gave "Influence of the American Revolution on the French Revolution" for the French
/// Revolution, "Carnation Revolution" for "Revolução Industrial" and the 2019 wildfires for the
/// Amazon rainforest, all with a page of exactly that name (meaning set, 16 Nov). Not when the
/// name leads to a list of meanings, a page sharing no word with the topic (Catalan "Gaudi" went
/// to "Plaer", enjoyment, 15 Nov), or one whose opening has a word the person ruled out.
fn exact_title(client: &reqwest::blocking::Client, code: &str, topic: &str) -> Option<String> {
    let name = topic.split_whitespace().filter(|w| !w.starts_with('-')).collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return None;
    }
    let mut url = reqwest::Url::parse(&format!("https://{code}.wikipedia.org/w/api.php")).ok()?;
    url.query_pairs_mut()
        .append_pair("action", "query")
        .append_pair("titles", &name)
        .append_pair("redirects", "1")
        .append_pair("prop", "pageprops|extracts")
        .append_pair("ppprop", "disambiguation")
        .append_pair("exintro", "1")
        .append_pair("explaintext", "1")
        .append_pair("format", "json")
        .append_pair("formatversion", "2")
        .append_pair("utf8", "1");
    let (_, body) = crate::browser::fetch_raw_page(client, url.as_str(), crate::browser::USER_AGENT_APP).ok()?;
    let data: serde_json::Value = serde_json::from_str(&body).ok()?;
    let page = data["query"]["pages"].get(0)?;
    if page.get("missing").is_some() || page["pageprops"].get("disambiguation").is_some() {
        return None;
    }
    let title = page["title"].as_str()?.to_string();
    let opening = page["extract"].as_str().unwrap_or_default();
    // An acronym or a code is filed under its full name: "23F" goes to "Golpe de Estado en
    // España de 1981", which shares no word with it, and search then read a book about it
    // (online decks, 17 Nov). An ordinary word still needs a shared word ("Gaudi" -> "Plaer").
    let code = is_code_name(&name);
    let named = shared_words(topic, &title).0 > 0 || code;
    // `page_fits` asks for a shared word too: for a code name, the page's own title stands in
    // for it, with the words the person ruled out still checked (23F read a TV host, 17 Nov).
    let checked_as = if code {
        let ruled_out: Vec<&str> = topic.split_whitespace().filter(|w| w.starts_with('-')).collect();
        format!("{title} {}", ruled_out.join(" "))
    } else {
        topic.to_string()
    };
    (named && page_fits(&title, opening, &checked_as)).then_some(title)
}

/// "23F", "11-S", "ONU", "NASA", "COVID-19": a name written as a code, never an ordinary word.
fn is_code_name(name: &str) -> bool {
    let word = name.trim();
    if word.split_whitespace().count() != 1 || word.chars().count() > 12 {
        return false;
    }
    let capitals = word.chars().filter(|c| c.is_uppercase()).count();
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    let digit = word.chars().any(|c| c.is_ascii_digit());
    (digit && letters > 0) || (capitals >= 2 && capitals == letters)
}

/// The best of Wikipedia's search hits for the topic (see `best_title`).
fn searched_title(topic: &str, hits: &dyn Fn(&str) -> Vec<String>) -> Option<String> {
    let mut titles = hits(topic);
    // A word left over from the asking ("mnn" for mañana, "explico bio") makes the all-words
    // search miss: when no hit shares half the topic, any of its words may match.
    if best_title(topic, &titles).is_none_or(|best| shared_words(topic, &best).0 * 2 < topic_words(topic).len()) {
        let excluded: Vec<&str> = topic.split_whitespace().filter(|w| w.starts_with('-')).collect();
        let any_word = format!("{} {}", topic_words(topic).join(" OR "), excluded.join(" "));
        for more in hits(any_word.trim()) {
            if !titles.contains(&more) {
                titles.push(more);
            }
        }
    }
    best_title(topic, &titles)
}

/// The article's text, cut to `max_chars`, with its address; None when it is too short to use.
fn read_article(client: &reqwest::blocking::Client, code: &str, title: &str, max_chars: usize) -> Option<(String, String, String)> {
    let title = title.to_string();
    let mut page = reqwest::Url::parse(&format!("https://{code}.wikipedia.org/w/api.php")).ok()?;
    page.query_pairs_mut()
        .append_pair("action", "query")
        .append_pair("prop", "extracts|pageprops")
        .append_pair("ppprop", "disambiguation")
        .append_pair("explaintext", "1")
        .append_pair("redirects", "1")
        .append_pair("titles", &title)
        .append_pair("format", "json")
        .append_pair("utf8", "1");
    let (_, body) = crate::browser::fetch_raw_page(&client, page.as_str(), crate::browser::USER_AGENT_APP).ok()?;
    let data: serde_json::Value = serde_json::from_str(&body).ok()?;
    let found = data["query"]["pages"].as_object()?.values().next()?;
    // A list of meanings is no article: "Mercury", "Python" and "Almagro" were read as the facts
    // of a deck, a list of planets, snakes, towns and clubs (meaning set, 16 Nov).
    if found["pageprops"].get("disambiguation").is_some() {
        log::info!("[deck] '{title}' is a list of meanings on Wikipedia; no article read");
        return None;
    }
    let text = found["extract"].as_str()?.to_string();
    let text = useful_part(&text, max_chars);
    if text.len() < 300 {
        return None;
    }
    let url = format!("https://{code}.wikipedia.org/wiki/{}", title.replace(' ', "_"));
    log::info!("[deck] topic read from Wikipedia ({code}): {} chars", text.len());
    Some((title, url, text))
}

/// Of Wikipedia's first hits, the one whose title shares the most words with the topic (the
/// search's own order breaks ties). Its first hit alone gave "Revolución Sandinista" for the
/// industrial revolution and a samba school for the Amazon (online decks, 14 Nov).
fn best_title(topic: &str, titles: &[String]) -> Option<String> {
    // A work named after the topic is not the topic: "Live at River Plate (album)" was the article
    // for a geography deck on the river (online decks, 15 Nov). Unless the person named the work.
    const WORKS: &[&str] = &["album", "song", "single", "film", "movie", "band", "tv series", "series", "video game", "novel", "play", "ep", "soundtrack", "pelicula", "cancion", "disco", "serie", "videojuego", "novela",
        // A list of meanings is no article at all.
        "disambiguation", "desambiguacion", "desambiguacio", "homonymie", "begriffsklarung", "disambigua", "doorverwijspagina"];
    let topic_plain = crate::routing::normalize(topic);
    let is_work = |t: &str| {
        let Some(open) = t.rfind('(') else { return false };
        let inner = crate::routing::normalize(&t[open..]);
        let inner = format!(" {} ", inner.split_whitespace().collect::<Vec<_>>().join(" "));
        WORKS.iter().any(|w| inner.contains(&format!(" {w} ")) && !format!(" {topic_plain} ").contains(&format!(" {w} ")))
    };
    let plain: Vec<String> = titles.iter().filter(|t| !is_work(t)).cloned().collect();
    let titles = if plain.iter().any(|t| shared_words(topic, t).0 > 0) { &plain[..] } else { titles };
    // Most words shared, then the fewest others ("Isaac Peral" before "Isaac Peral (A-0)"),
    // then the search's own order.
    let best = titles.iter().map(|t| shared_words(topic, t)).max()?;
    titles.iter().find(|t| shared_words(topic, t) == best).cloned()
}

/// The topic's own words: "-football" is a word to leave out, not one to look for.
fn topic_words(topic: &str) -> Vec<String> {
    let kept: Vec<&str> = topic.split_whitespace().filter(|w| !w.starts_with('-')).collect();
    crate::routing::normalize(&kept.join(" ")).split_whitespace().filter(|w| w.chars().count() >= 3).map(str::to_string).collect()
}

/// What the person said the topic is NOT: "the river plate for geography, the actual river not
/// the football team" got three football club sites (online decks, 15 Nov). Up to two words
/// after "not", "no", "pas", "nicht", "niet", "non" that are not joining words.
pub fn excluded_words(request: &str) -> Vec<String> {
    // Only up to the end of that part of the sentence: "python, not the snake lol, the one for
    // coding" ruled out "coding" too (meaning set, 16 Nov).
    let Some(said) = request
        .split(|c: char| matches!(c, ',' | '.' | ';' | '?' | '!' | '\n' | '(' | ')'))
        .find(|part| crate::routing::normalize(part).split_whitespace().any(|w| ["not", "no", "pas", "nicht", "niet", "non", "nao", "ni"].contains(&w)))
    else {
        return Vec::new();
    };
    let words: Vec<String> = crate::routing::normalize(said).split_whitespace().map(str::to_string).collect();
    const NOT: &[&str] = &["not", "no", "pas", "nicht", "niet", "non", "nao", "ni"];
    const JOINING: &[&str] = &["the", "a", "an", "el", "la", "los", "las", "un", "una", "le", "les", "de", "del", "der", "die", "das", "het", "il", "lo", "o", "os", "that", "this", "es", "is", "que", "about", "sobre"];
    let Some(at) = words.iter().position(|w| NOT.contains(&w.as_str())) else { return Vec::new() };
    // About the person, not the topic: "no tengo nada hecho", "no tngo ni idea", "no trobe res"
    // ruled out "nada", "idea" and "trobe" (online decks, 17 Nov).
    const SELF: &[&str] = &[
        "tengo", "tngo", "tinc", "tenemos", "tenim", "se", "sabemos", "sabem", "puedo", "puc", "encuentro", "trobe", "trobo", "trobem", "have", "know", "find", "can",
        "sais", "trouve", "ai", "tenho", "sei", "encontro", "consigo", "habe", "weiss", "finde", "heb", "weet", "vind", "ho", "trovo", "so", "hay", "hi", "entiendo", "entenc",
    ];
    const NOTHING: &[&str] = &["nada", "res", "nothing", "anything", "idea", "rien", "nichts", "niente", "nulla", "niks", "nao"];
    if words.get(at + 1).is_some_and(|w| SELF.contains(&w.as_str())) || words[at + 1..].iter().take(3).any(|w| NOTHING.contains(&w.as_str())) {
        return Vec::new();
    }
    words[at + 1..].iter().filter(|w| !JOINING.contains(&w.as_str()) && w.chars().count() >= 4).take(2).cloned().collect()
}

/// The query without the number of slides: "clara campoamor 10 diapositivas" searched "Clara
/// Campoamor 10" and listed street addresses as sources (online decks, 17 Nov). Only a number
/// the request puts next to a word for slides; "Apollo 11" keeps its number.
pub fn without_slide_count(query: &str, request: &str) -> String {
    // And "fa" from "x fa" (por favor) when the request says it: "FA Cup" keeps its FA.
    let plain_request = format!(" {} ", crate::routing::normalize(request));
    let please = [" x fa ", " xfa ", " porfa ", " plis "].iter().any(|p| plain_request.contains(p));
    let query = if please {
        let kept: Vec<&str> = query.split_whitespace().filter(|w| !w.eq_ignore_ascii_case("fa")).collect();
        if kept.is_empty() { query.to_string() } else { kept.join(" ") }
    } else {
        query.to_string()
    };
    let query = query.as_str();
    const SLIDES: &[&str] = &["diapositivas", "diapositiva", "diapos", "slides", "slide", "folien", "folie", "diapositives", "diapositive", "dias", "laminas", "paginas", "pages", "transparencias", "dispositivas"];
    let said: Vec<String> = crate::routing::normalize(&request.replace('-', " ")).split_whitespace().map(str::to_string).collect();
    let counts: Vec<&String> = said
        .iter()
        .enumerate()
        .filter(|(i, w)| w.chars().all(|c| c.is_ascii_digit()) && (said.get(i + 1).is_some_and(|n| SLIDES.contains(&n.as_str())) || (*i > 0 && SLIDES.contains(&said[i - 1].as_str()))))
        .map(|(_, w)| w)
        .collect();
    if counts.is_empty() {
        return query.to_string();
    }
    let kept: Vec<&str> = query.split_whitespace().filter(|w| !counts.iter().any(|c| c.as_str() == *w)).collect();
    if kept.is_empty() { query.to_string() } else { kept.join(" ") }
}

/// Whether a query names anything: "de" alone was looked up and read nothing (Qwen, 23F, 17 Nov).
pub fn names_something(query: &str) -> bool {
    query.split_whitespace().any(|w| {
        let plain = crate::routing::normalize(w);
        plain.chars().count() >= 3 && !ASKING.contains(&plain.as_str()) || w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_alphabetic())
    })
}

/// The topic with "-word" for each word to leave out, as Wikipedia and web search read it.
pub fn with_exclusions(topic: &str, excluded: &[String]) -> String {
    let mut query = topic.to_string();
    for word in excluded {
        query.push_str(&format!(" -{word}"));
    }
    query
}

/// A web page worth reading for the topic: its title shares a word with it and is not a
/// bot check. "Spotify – Web Player", "Client Challenge" and a music label called "Apagao"
/// were listed as a deck's sources (online decks, 15 Nov).
/// A web page fit to list under a deck: about the topic, without a word the person ruled out,
/// and actually read (ESPN and the club's own site were listed under the river deck with nothing
/// read from them, online decks, 15 Nov).
pub fn page_fits(title: &str, text: &str, topic: &str) -> bool {
    let ruled_out: Vec<String> = topic.split_whitespace().filter_map(|w| w.strip_prefix('-')).map(crate::routing::normalize).collect();
    let head = crate::routing::normalize(&format!("{title} {}", text.chars().take(1_500).collect::<String>()));
    text.trim().chars().count() >= 200 && source_fits(title, topic) && !head.split_whitespace().any(|w| ruled_out.iter().any(|r| r == w))
}

pub fn source_fits(title: &str, topic: &str) -> bool {
    let lower = title.to_lowercase();
    const WALLS: &[&str] = &["client challenge", "just a moment", "access denied", "attention required", "verify you are human", "are you a robot", "captcha", "403 forbidden", "page not found", "404"];
    !WALLS.iter().any(|w| lower.contains(w)) && shared_words(topic, title).0 > 0 && !shop_or_stream(&lower, topic)
}

/// A shop or a streaming page under a topic that is neither: "Nail Reformation | Dreamy &
/// Reusable Press-Ons" was a source of a Reformation deck and "Watch Chernobyl | HBO Max" of a
/// Chernobyl one (online decks, 17 Nov). Kept when the topic is a show, a film or a product.
fn shop_or_stream(title_lower: &str, topic: &str) -> bool {
    let wanted = crate::routing::normalize(topic);
    const ABOUT_SHOWS_OR_THINGS: &[&str] = &["series", "serie", "show", "film", "movie", "pelicula", "pel licula", "season", "temporada", "episode", "episodio", "product", "producto", "buy", "comprar", "price", "precio", "video", "videos", "youtube", "tiktok", "youtuber"];
    if ABOUT_SHOWS_OR_THINGS.iter().any(|w| wanted.split_whitespace().any(|t| t == *w)) {
        return false;
    }
    const SHOP: &[&str] = &["press-on", "press on", "buy now", "add to cart", "free shipping", "envio gratis", "envío gratis", "shop now", "| shop", "| store", "tienda online", "on sale", "discount code", "% off", "amazon.", "| amazon", "aliexpress", "etsy", "ebay"];
    const STREAM: &[&str] = &["| hbo max", "hbo max", "| netflix", "netflix", "prime video", "disney+", "| max", "watch online", "ver online", "stream now", "| filmin", "| movistar plus",
        // A video page has no text to take facts from: "videos 23f coronel tejero, golpe de
        // estado - YouTube" was a source of a 23F deck (online decks, 18 Nov).
        "- youtube", "| youtube", "youtube.com", "| tiktok", "- tiktok", "tiktok.com"];
    title_lower.starts_with("watch ") || SHOP.iter().any(|w| title_lower.contains(w)) || STREAM.iter().any(|w| title_lower.contains(w))
}

/// (words the title shares with the topic, minus the title's other words).
fn shared_words(topic: &str, title: &str) -> (usize, isize) {
    let wanted = topic_words(topic);
    // "amazonas" and "Amazonas", "revolucion" and "Revolución", "volcanes" and "volcán": the
    // same word when the first five letters agree.
    // Only for long words: "plate" matched "plateau" and "classe" "classicisme" (15 Nov).
    let same = |a: &str, b: &str| a == b || (a.chars().count() >= 6 && b.chars().count() >= 6 && a.chars().take(5).eq(b.chars().take(5)));
    let words: Vec<String> = crate::routing::normalize(title).split_whitespace().map(str::to_string).collect();
    let shared = words.iter().filter(|w| wanted.iter().any(|t| same(t, w))).count();
    (shared, -((words.len() - shared) as isize))
}

/// The article without its reference sections, cut at a sentence end.
fn useful_part(text: &str, max_chars: usize) -> String {
    const END_SECTIONS: &[&str] = &[
        "== References", "== See also", "== External links", "== Notes", "== Referencias", "== Véase también", "== Enlaces externos",
        "== Notas", "== Referències", "== Vegeu també", "== Enllaços externs", "== Références", "== Voir aussi", "== Liens externes",
        "== Referências", "== Ver também", "== Ligações externas", "== Note", "== Voci correlate", "== Collegamenti esterni",
        "== Einzelnachweise", "== Siehe auch", "== Weblinks", "== Literatur", "== Bibliografía", "== Bibliografia",
    ];
    let mut body = text;
    for end in END_SECTIONS {
        if let Some(at) = body.find(end) {
            body = &body[..at];
        }
    }
    let squeezed: String = body.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    if squeezed.len() <= max_chars {
        return squeezed;
    }
    let mut cut = max_chars;
    while !squeezed.is_char_boundary(cut) {
        cut -= 1;
    }
    let head = &squeezed[..cut];
    head.rfind(". ").map(|at| head[..=at].to_string()).unwrap_or_else(|| head.to_string())
}

/// What the web's first pages say on the topic, after the article's facts.
pub fn web_facts_block(text: &str) -> String {
    format!("\n\nMore facts from web pages on the same topic (use what agrees with the rest; leave out what is not about the topic):\n{}", text.trim())
}

/// The facts as the engine reads them, after the request.
pub fn facts_block(title: &str, text: &str) -> String {
    format!("\n\nFacts from Wikipedia (\"{title}\"). Take names, dates and numbers from here; leave out what is not here:\n{text}")
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_deck_on_all_this_takes_the_chat_s_topic() {
        for asked in ["make 6 slides on all this", "hazme una presentacion con todo esto", "una presentación sobre eso", "slides about it", "fes-me diapositives sobre tot aixo", "make a deck of all that", "make 4 slides with the source on each one", "haz 5 diapositivas con una foto en cada una"] {
            assert!(super::topic_points_back(asked), "{asked}: {:?}", super::topic_of(asked));
        }
        for asked in ["make 6 slides on the french revolution", "slides about volcanoes for my class", "hazme una presentacion sobre todo lo que sabes de los volcanes", "a deck on Title IX", "make slides on each planet", "slides on open source software"] {
            assert!(!super::topic_points_back(asked), "{asked}: {:?}", super::topic_of(asked));
        }
    }

    #[test]
    fn a_shop_or_a_stream_is_no_source_of_a_school_topic() {
        assert!(!super::source_fits("Nail Reformation | Dreamy & Reusable Press-Ons", "Reformation"));
        assert!(!super::source_fits("Watch Chernobyl | HBO Max", "Chernobyl"));
        assert!(super::source_fits("Chernobyl disaster - Wikipedia", "Chernobyl"));
        assert!(super::source_fits("Watch Chernobyl | HBO Max", "Chernobyl serie HBO"), "the show itself");
        assert!(!super::source_fits("videos 23f coronel tejero, golpe de estado - YouTube", "23F golpe de estado"));
        assert!(super::source_fits("videos 23f coronel tejero - YouTube", "videos del 23F"), "videos asked for");
    }

    #[test]
    fn a_long_leftover_with_a_code_name_is_that_name() {
        assert_eq!(super::topic_fallback("mi profe de historia quiere que expliquemos el 23F delante de toda la clase, tu me lo puedes preparar para proyectarlo?"), "23F");
        assert_eq!(super::topic_fallback("slides about the french revolution"), super::topic_of("slides about the french revolution"));
    }

    #[test]
    fn a_name_typed_without_its_accent_is_tried_as_the_titles_spell_it() {
        let titles = vec!["Premis Gaudí".to_string(), "Casa Batlló".to_string()];
        assert_eq!(super::accented_spelling("Gaudi", &titles).as_deref(), Some("Gaudí"));
        assert_eq!(super::accented_spelling("Gaudí", &titles), None, "already written so");
        assert_eq!(super::accented_spelling("Mars", &titles), None);
        let cities = vec!["Córdoba (España)".to_string()];
        assert_eq!(super::accented_spelling("Cordoba -argentina", &cities).as_deref(), Some("Córdoba -argentina"));
    }

    #[test]
    fn the_topic_loses_the_slide_count_and_the_persons_own_state() {
        assert_eq!(super::without_slide_count("Clara Campoamor 10 FA", "clara campoamor 10 diapositivas x fa, con datos de verdad"), "Clara Campoamor");
        assert_eq!(super::without_slide_count("FA Cup", "slides on the FA Cup final"), "FA Cup");
        assert_eq!(super::without_slide_count("Reformation", "eine Präsentation mit 5 Folien über die Reformation"), "Reformation");
        assert_eq!(super::without_slide_count("CRISPR gene editing 6", "Make me a 6-slide deck on CRISPR gene editing"), "CRISPR gene editing");
        assert_eq!(super::without_slide_count("Apollo 11", "slides about apollo 11 for class"), "Apollo 11", "the name's own number stays");
        assert!(!super::names_something("de"));
        assert!(super::names_something("23F"));
        assert!(super::names_something("Deltawerken"));
        assert_eq!(super::query_without_asking("Papa Leone XIV presentazione"), "Papa Leone XIV");
        assert_eq!(super::query_without_asking("Malcolm X"), "Malcolm X");
        assert!(super::excluded_words("mañana tengo que exponer lo del volcan de la palma en clase y no tengo nada hecho").is_empty());
        assert!(super::excluded_words("q es pa fisica y no tngo ni idea jaja").is_empty());
        assert!(super::excluded_words("fes-me una presentació dels Enfarinats d'Ibi, que l'hem de presentar a classe i no trobe res").is_empty());
        assert_eq!(super::excluded_words("the actual river not the football team lol"), vec!["football".to_string(), "team".to_string()]);
    }

    #[test]
    fn a_code_name_is_taken_where_wikipedia_files_it() {
        assert!(super::is_code_name("23F"));
        assert!(super::is_code_name("11-S"));
        assert!(super::is_code_name("ONU"));
        assert!(super::is_code_name("COVID-19"));
        assert!(!super::is_code_name("Gaudi"), "an ordinary word still needs a shared word");
        assert!(!super::is_code_name("gaudi"));
        assert!(!super::is_code_name("Mercury"));
        assert!(!super::is_code_name("1981"), "a year alone is no name");
        assert!(!super::is_code_name("French Revolution"));
    }

    use super::*;

    #[test]
    fn the_query_without_asking_words_or_marks() {
        assert_eq!(query_without_asking("Folien den Mars"), "Mars");
        assert_eq!(query_without_asking("mercurio:"), "mercurio");
        assert_eq!(query_without_asking("Sol, estrela,"), "Sol estrela");
    }

    #[test]
    fn a_list_of_meanings_gives_the_one_the_message_describes() {
        let list = "River Plate may refer to:\n==Places==\n* [[Río de la Plata]], a river and large estuary between Argentina and Uruguay\n==Sports==\n* [[Club Atlético River Plate]], an Argentine sports club\n** [[Estadio Monumental Antonio Vespucio Liberti]], also known as River Plate Stadium, where the above team plays\n*[[Club River Plate (Asunción)]], a Paraguayan football club\n==See also==\n*''[[Live at River Plate]]'', a DVD by Australian rock band AC/DC\n*[[Platte River]], a river in North America\n";
        assert_eq!(excluded_words("need a presentation on python, not the snake lol, the one for coding"), vec!["snake".to_string()]);
        let message = "can you put together a presentation on the river plate for geography? the actual river not the football team lol";
        assert_eq!(meaning_by_words(&meanings_in(list, &excluded_words(message)), "River Plate", message, &excluded_words(message)).as_deref(), Some("Río de la Plata"));
        // The club, when that is what the message describes.
        let message = "slides about river plate the argentine sports club";
        assert_eq!(meaning_by_words(&meanings_in(list, &[]), "River Plate", message, &[]).as_deref(), Some("Club Atlético River Plate"));
        let es = "* '''[[Mercurio (elemento)]]''', un elemento químico de número atómico 80;\n* '''[[Mercurio (planeta)]]''', el planeta del sistema solar más próximo al Sol;\n* '''''[[El Mercurio]]''''', un diario chileno\n* '''[[Giove (astronomia)|Giove]]''' – [[pianeta]] del [[sistema solare]]";
        let found = meanings_in(es, &[]);
        assert_eq!(found[1], ("Mercurio (planeta)".to_string(), "el planeta del sistema solar más próximo al Sol;".to_string()));
        assert_eq!(found[2].0, "El Mercurio");
        assert_eq!(found[3], ("Giove (astronomia)".to_string(), "pianeta del sistema solare".to_string()));
        let java = "* '''[[Java (lenguaje de programación)]]''', originalmente desarrollado por Sun Microsystems\n** '''[[API Java]]''' es una interfaz de programación de aplicaciones para los programadores";
        assert_eq!(meaning_by_words(&meanings_in(java, &[]), "Java", "quiero una presentacion de java, ando aprendiendo a programar", &[]).as_deref(), Some("Java (lenguaje de programación)"));
        // No hint in the message: nothing chosen, today's search stands.
        assert_eq!(meaning_by_words(&meanings_in(list, &[]), "River Plate", "make a deck on river plate", &[]), None);
    }

    #[test]
    fn the_topic_without_the_asking() {
        assert_eq!(topic_of("hazme una presentación sobre los volcanes de Canarias"), "volcanes canarias");
        assert_eq!(topic_of("make me a 6 slide deck about the French Revolution for my history class"), "french revolution");
        assert_eq!(topic_of("el jueves expongo en fisica sobre la energia nuclear, me preparas algo pa proyectar? unas seis"), "energia nuclear");
        assert_eq!(topic_of("fais-moi une présentation sur la Révolution française pour lundi"), "revolution francaise");
        assert_eq!(topic_of("slides on black holes pls, 8 of them"), "black holes");
        assert_eq!(topic_of("ppt de la fotosintesis porfa"), "fotosintesis");
        assert_eq!(topic_of("faz uns slides sobre o rio tejo pra escola"), "rio tejo");
        assert_eq!(topic_of("vull ensenyar a classe alguna cosa sobre el poble de Peratallada"), "peratallada");
    }

    #[test]
    fn the_hit_that_shares_the_topic_wins() {
        let hits = |t: &[&str]| t.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(best_title("rio tejo", &hits(&["Escola de Samba do Rio", "Rio Tejo", "Lisboa"])).as_deref(), Some("Rio Tejo"));
        assert_eq!(best_title("revolucion francesa exponer", &hits(&["Revolución rusa", "Revolución francesa"])).as_deref(), Some("Revolución francesa"));
        assert_eq!(best_title("energia nuclear", &hits(&["Central nuclear", "Energía nuclear"])).as_deref(), Some("Energía nuclear"));
        assert_eq!(best_title("xyz", &hits(&["First", "Second"])).as_deref(), Some("First"), "nothing shared: the search's order");
        assert_eq!(best_title("marie curie", &hits(&["Marie Curie (film)", "Marie Curie"])).as_deref(), Some("Marie Curie"), "fewest other words");
        assert_eq!(best_title("xyz", &[]), None);
        assert_eq!(best_title("river plate", &hits(&["Iranian plateau", "Río de la Plata (river)"])).as_deref(), Some("Río de la Plata (river)"), "plate is not plateau, and river is shared");
        assert_eq!(shared_words("river plate", "Iranian plateau").0, 0);
        assert_eq!(query_without_asking("Gaudi per a demà"), "Gaudi");
        assert_eq!(query_without_asking("23F explicación para clase de historia"), "23F");
        assert_eq!(query_without_asking("Foto agujero negro M87* física"), "Foto agujero negro M87*");
        assert_eq!(query_without_asking("historia"), "historia", "nothing left: kept as it was");
        assert_eq!(query_without_asking("Toledo el pueblo excursión"), "Toledo");
        assert_eq!(query_from_message("23 Febrero 1946 Argentina", "explica el 23F en clase, el 23 de febrero").as_deref(), Some("23 Febrero"), "the engine's year and country are not the person's");
        assert_eq!(query_from_message("Papa Leone XIV non esiste", "mi fai una presentazione su papa Leone XIV?").as_deref(), Some("Papa Leone XIV"));
        assert_eq!(query_from_message("Volcano facts", "hazme unas diapos del Teide"), None);
        assert_eq!(best_title("river plate -football", &hits(&["Club Atlético River Plate", "Río de la Plata"])).as_deref(), Some("Club Atlético River Plate"), "the minus word is not a topic word (the search itself leaves it out)");
    }

    #[test]
    fn what_the_topic_is_not_and_which_pages_fit() {
        assert_eq!(excluded_words("a presentation on the river plate, the actual river not the football team lol"), vec!["football".to_string(), "team".to_string()]);
        assert!(excluded_words("hazme unas diapos del volcan de la palma").is_empty());
        assert_eq!(with_exclusions("river plate", &["football".to_string()]), "river plate -football");
        assert!(source_fits("Erupción volcánica de La Palma de 2021", "volcan palma"));
        assert!(!source_fits("Spotify – Web Player", "volcan palma"));
        assert!(!source_fits("Client Challenge", "reformation"));
    }

    #[test]
    fn reference_sections_go_and_the_cut_ends_a_sentence() {
        let text = "Intro sentence one. Sentence two is here.\n\n== History ==\nMore. Even more.\n== References ==\n1. junk";
        let out = useful_part(text, 1000);
        assert!(!out.contains("junk") && out.contains("== History =="));
        let cut = useful_part("One two three. Four five six. Seven eight nine.", 30);
        assert_eq!(cut, "One two three. Four five six.");
    }

    #[test]
    fn a_work_named_after_the_topic_is_not_the_topic() {
        let titles = vec!["Live at River Plate (album)".to_string(), "River Plate".to_string()];
        assert_eq!(super::best_title("River Plate -football", &titles).as_deref(), Some("River Plate"));
        let only = vec!["Thriller (album)".to_string(), "Thriller (genre)".to_string()];
        assert_eq!(super::best_title("Thriller album", &only).as_deref(), Some("Thriller (album)"), "the album, when it is what was asked");
    }

    #[test]
    fn a_page_is_listed_only_when_read_and_not_ruled_out() {
        let long = "The estuary is formed by the confluence of the Uruguay and the Paraná rivers. ".repeat(4);
        assert!(super::page_fits("River Plate basin", &long, "River Plate -football"));
        assert!(!super::page_fits("River Plate Scores - ESPN", "", "River Plate -football"), "nothing read");
        let club = format!("River Plate is a football club from Buenos Aires. {long}");
        assert!(!super::page_fits("River Plate official site", &club, "River Plate -football"), "ruled out");
    }
}
