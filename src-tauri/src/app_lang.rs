//! The language of the person's message, for the few lines the APP writes
//! itself (the offline note, the Images reply, a change that did not stick,
//! the deck note). Those existed only in Spanish and English, so French,
//! Catalan and Portuguese asks got a Spanish or English line under an answer
//! in their language (hand review, 11-10: 17 of 200 answers).

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lang {
    En,
    Es,
    Ca,
    Fr,
    Pt,
    It,
    De,
    Nl,
}

/// Words that mark one language and not its neighbours.
const MARKS: &[(Lang, &[&str])] = &[
    // English too: a long English text with "was" and "die" in it read as German, and an
    // English essay got a German paragraph (v154, d30, 11-11).
    (Lang::En, &["the", "and", "of", "to", "is", "that", "with", "for", "were", "this", "it", "by", "from", "which", "their", "have", "has", "they", "would"]),
    (Lang::Ca, &["m'ha", "t'ha", "l'ha", "s'ha", "n'ha", "escrit", "m'han", "t'han", "què", "és", "amb", "també", "això", "aquest", "aquesta", "vull", "avui", "demà", "perquè", "quin", "quina", "dels", "puc", "tinc", "molt", "gràcies", "fes", "fes-me", "sisplau", "més", "meu", "meva", "nosaltres", "escriu", "escriu-me", "fer", "per", "els", "fes-ne", "posa", "doncs", "seva", "seu", "necessito", "unes", "uns", "diapositives", "vuit", "dues", "aquestes", "aquests", "afegeix", "afegeix-ne", "quantes", "quants", "ara", "massa", "mica", "línia", "linia", "temps", "segona", "segon", "només", "nomes", "abans", "treu", "torna", "torna-la", "fes-ne", "vull", "esquema-ho", "pots", "ahir", "veïns", "veins", "signa", "reunió", "propera",
        // Everyday words typed without accents (night round, 16 Nov).
        "ho", "hi", "altra", "altres", "vegada", "dilluns", "dimarts", "dimecres", "dijous", "divendres", "dissabte", "diumenge", "ordinador", "fent", "siguin", "digues",
        // "quant em costaria anar-me'n del pis al març?" was answered in Portuguese.
        "quant", "em", "pis", "març", "anar", "vindre", "meua", "meues", "hauria", "estic", "tens", "teu", "teva", "teua", "llavors", "aleshores",
        // "Les meues converses les llegeix algú de GreenCube?" was answered in French.
        "converses", "llegeix", "algú", "algu", "meus", "teues", "nostres", "vostres",
        // "una pregunta q no te res a veure, quants anys te la terra" read as Spanish (long-chat set L05, m78 Cube 4B).
        "res", "anys", "veure", "tornem", "tornem-hi", "entenc", "l'entenc", "gens", "aixo", "perque",
        // "Sí o no: l'inventari de la botiga és esta nit?" got a Spanish note: Valencian writes "esta".
        "botiga", "nit", "feina", "inventari", "l'inventari", "vesprada", "matí",
        // "qui va guanyar l'eurocopa femenina de l'any passat" read as French on "qui" (round 4, 19 Nov).
        "guanyar", "guanyat", "guanya", "passat", "l'any", "aquell", "aquella", "quan", "d'on",
        // "i quin dia de la setmana cau", "quin idioma es parla a andorra", "com es diu 'núvol'" were read as Spanish
        // or English.
        "setmana", "cau", "falten", "parla", "parlen", "diu", "explica'm", "digue'm", "l'aigua", "línies", "linies",
        // "respon a l'Ana" was answered in French, "deixa de cobrar-me Amazon Prime" in Portuguese
        // (agent set, Cube, m32, 22 Nov).
        "respon", "respon-li", "contesta-li", "digues-li", "envia-li", "escriu-li", "esborra", "arxiva", "endreça", "endreca", "correus", "correu", "baixades",
        "descàrregues", "descarregues", "cobrar-me", "deixa", "deixeu", "endreça'm", "endreca'm", "endreçam", "endrecam", "endreça", "posa'm", "busca'm", "troba", "troba'm", "fitxers", "cançó", "canço",
        // "digues-li al Marcos que les postres les porto jo" was answered in French on its two "les".
        "jo", "porto", "li", "quantes", "quants", "reserves", "obre-me'l", "fes-me'n",
        // "Llegeix-me les notes de fotosíntesi" was answered in French.
        "llegeix", "llegeix-me", "fotosíntesi", "fotosintesi", "apunts", "diapositives", "endreça", "arxiva'l"]),
    (Lang::Fr, &["je", "est", "les", "des", "une", "pour", "avec", "quoi", "quel", "quelle", "pourquoi", "comment", "aujourd'hui", "ça", "c'est", "merci", "stp", "svp", "moi", "fais", "fais-moi", "mon", "ma", "sur", "qui", "qu'est-ce", "et", "ajoute", "ajouter", "enlève", "enleve", "mets", "dans", "aussi", "plutôt", "plutot",
        // "j'ai un exposé sur ChatGPT vendredi, tu peux me faire un support" got a Spanish deck (online decks, 14 Nov).
        "j'ai", "peux", "veux", "faire", "pouvez", "voudrais", "pas", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"]),
    // "com" and "sobre" are Catalan and Spanish words too: a Catalan ask for slides
    // ("...sobre la Renaixença catalana, vuit com a molt") got a Portuguese deck (v152, d03, 11-11).
    (Lang::Pt, &["você", "voce", "não", "nao", "uma", "qual", "quanto", "hoje", "obrigado", "obrigada", "isso", "ganhou", "quem", "faz", "faça", "meu", "minha", "também", "porquê", "então", "vocês", "fazer", "muito", "obrigad", "pra", "põe", "acrescenta", "cartões", "exemplo", "faz-me", "mim", "tá", "falando", "dois", "duas", "uns", "umas", "coloca", "você", "agora", "fica", "também",
        "um", "melhor", "ainda", "tudo", "onde", "ele", "ela", "eles", "elas", "esse", "essa", "isto", "sim", "tem", "ao", "aos"]),
    // "una", "ha", "come", "cosa" are everyday Spanish too: a Spanish rental contract read as Italian ("una" five
    // times) and its answers came back in Italian.
    (Lang::It, &["che", "è", "il", "della", "sono", "quando", "oggi", "perché", "grazie", "chi", "vinto", "fammi", "sulla", "anche", "questo", "questa", "molto",
        // "mi fai una presentazione su Civita di Bagnoregio?" got a Spanish deck (online decks, 14 Nov).
        "fai", "di", "puoi", "vorrei", "sul", "nel", "dei", "degli", "ciao",
        "mio", "mia", "tuo", "tua", "scrivi", "dimmi", "gli", "alla", "alle", "dal", "dalla", "nella", "nelle", "ho", "hai", "tutto", "tutti", "ancora", "sempre", "adesso", "dopo", "bene", "fare", "essere", "avere"]),
    // Not "was" or "die", English words too: "No, November 26, 2025, was a Friday... was a Thursday" got the offline
    // note in German.
    (Lang::De, &["der", "das", "ist", "und", "nicht", "wie", "heute", "ich", "bitte", "warum", "wer", "mir", "eine", "über", "mach", "danke", "auch"]),
    // Dutch: "kun je een mailtje schrijven naar mijn huisbaas" was answered in Spanish.
    (Lang::Nl, &["een", "het", "ik", "niet", "mijn", "naar", "kun", "kunt", "zijn", "voor", "maar", "ook", "waarom", "graag", "bedankt", "alsjeblieft", "maak", "mij", "jij", "wij", "hoe", "deze", "dit", "nog", "heb", "wil", "morgen"]),
];

/// The language the person set the app to (sent with every message). A message too short or
/// too slangy to show its own language is read in it: "pon algo tranqui en spotify pa estudiar"
/// got "Opened ... in Spotify" in English in a Spanish app (devil set, Hector, 22 Nov).
static UI: std::sync::Mutex<Option<Lang>> = std::sync::Mutex::new(None);

pub fn set_ui(code: &str) {
    let lang = match code.get(..2).unwrap_or("").to_ascii_lowercase().as_str() {
        "es" => Some(Lang::Es),
        "ca" => Some(Lang::Ca),
        "fr" => Some(Lang::Fr),
        "pt" => Some(Lang::Pt),
        "it" => Some(Lang::It),
        "de" => Some(Lang::De),
        "nl" => Some(Lang::Nl),
        "en" => Some(Lang::En),
        _ => None,
    };
    if let Ok(mut ui) = UI.lock() {
        *ui = lang;
    }
}

fn ui() -> Option<Lang> {
    UI.lock().ok().and_then(|ui| *ui)
}

/// The language the app is set to, when the chat has said it.
pub(crate) fn ui_lang() -> Option<Lang> {
    ui()
}

/// Everyday English that no other language here writes: "play lofi on spotify", "tidy my
/// downloads" show no English mark yet are plainly English.
const ENGLISH_EVERYDAY: &[&str] = &[
    "my", "you", "your", "what", "how", "can", "please", "pls", "some", "something", "play", "make", "summarise", "summarize",
    "tidy", "find", "show", "open", "send", "write", "reply", "cancel", "stop", "unsubscribe", "archive", "move", "email", "emails", "inbox", "files", "song",
    "music", "folder", "all", "any", "just", "about", "tell", "get", "need", "want", "much", "many", "does", "did", "who", "when", "why", "where", "ok", "yes",
];

/// Catalan nouns in "-ció" ("la informació"), told from Spanish past tenses, which end the same
/// ("nació", "creció"). Some endings are never or hardly ever a Spanish verb; the rest count
/// where a noun stands. Spanish puts "la" before a verb too ("la conoció").
/// `surely_not_spanish`: the app is in Catalan and nothing in the message is only Spanish.
fn catalan_noun(before: Option<&str>, word: &str, surely_not_spanish: bool) -> bool {
    if ["cions", "cció", "pció", "tució", "bució", "cució"].iter().any(|e| word.ends_with(e)) || (word.ends_with("ació") && word.chars().count() > 7 && !matches!(word, "desgració" | "congració" | "complació")) {
        return true;
    }
    if !word.ends_with("ció") {
        return false;
    }
    if word.starts_with("l'") || word.starts_with("d'") {
        return true;
    }
    match before {
        Some("la" | "nostra" | "vostra") if surely_not_spanish && !word.ends_with("eció") && !word.ends_with("oció") => true,
        Some("la") => word.ends_with("ació") || word.ends_with("ució"),
        Some(w) => matches!(w, "l" | "d" | "una" | "d'una" | "de" | "en" | "sobre" | "sense" | "cada" | "bona" | "gran" | "nova") || MARKS.iter().any(|(lang, list)| *lang == Lang::Ca && list.contains(&w)),
        None => false,
    }
}

pub fn of(message: &str) -> Lang {
    of_in(message, ui())
}

/// `of`, by what the message shows alone: the app's own language is no sign of the one typed.
pub fn shown(message: &str) -> Lang {
    of_in(message, None)
}

/// `of`, with the app's language given.
fn of_in(message: &str, ui: Option<Lang>) -> Lang {
    let lower = crate::text_safe::lower(&message);
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-' && c != '·').filter(|w| !w.is_empty()).collect();
    let score = |list: &[&str]| words.iter().filter(|w| list.contains(w)).count();
    let only_spanish_words = score(&["los", "las", "por", "para", "con", "pero", "está", "también", "hay", "muy", "sus", "cuando", "donde", "como", "y", "cuándo", "dónde", "cómo", "quién", "qué", "cuál"]);
    let catalan_app = ui == Some(Lang::Ca);
    let surely_not_spanish = catalan_app && only_spanish_words == 0 && !lower.contains(['ñ', '¿', '¡']);
    // Word endings only one language has: "presentació", "motivació" (Catalan; Spanish
    // writes -ción), "apresentação" (Portuguese). A French "fais-moi une présentation de 6
    // diapos sur la photosynthèse" was answered in Spanish (blind conversations, 11-11).
    let ending = |lang: Lang| {
        words
            .iter()
            .enumerate()
            .filter(|(i, w)| match lang {
                Lang::Ca => catalan_noun(i.checked_sub(1).map(|before| words[before]), w, surely_not_spanish),
                // Typed without accents too: "faz slides sobre a revolucao industrial" read
                // English Wikipedia and got the Carnation Revolution (meaning set, 16 Nov).
                // Long words only: "cacao" is Spanish and English.
                Lang::Pt => w.ends_with("ção") || w.ends_with("ções") || (w.chars().count() > 6 && (w.ends_with("cao") || w.ends_with("coes"))),
                Lang::It => w.ends_with("zione") || w.ends_with("zioni"),
                _ => false,
            })
            .count()
    };
    // French endings Spanish and Catalan never write ("chronologique", "française", "histoire"): one mark each, so a
    // French marker word is still needed. "frise chronologique de la revolution francaise stp" was answered in Spanish.
    let french_endings = words
        .iter()
        .filter(|w| w.chars().count() > 5 && ["ique", "iques", "aise", "aises", "oire", "oires", "eux", "euse"].iter().any(|e| w.ends_with(e)))
        .count();
    // Catalan's past with "va": "qui va guanyar el nobel" (Spanish says "va a ganar", French "qui a gagné"). Read as
    // French on "qui", then answered in Spanish, and "i en castellà?" then got the answer in Catalan.
    let catalan_past = words
        .windows(2)
        .filter(|pair| {
            matches!(pair[0], "va" | "van" | "vaig" | "vam" | "vas" | "vau")
                && pair[1].chars().count() > 3
                && !matches!(pair[1], "hacer" | "haber" | "tener" | "poner" | "ser")
                && ["ar", "er", "ir", "re"].iter().any(|e| pair[1].ends_with(e))
        })
        .count();
    let catalan_past = catalan_past + words.iter().filter(|w| ["-ho", "-li", "-hi", "-ne", "-me'n", "-te'n", "-se'n", "-nos-en"].iter().any(|e| w.ends_with(e) && w.chars().count() > 5)).count();
    let best = MARKS
        .iter()
        .map(|(lang, list)| (*lang, score(list) + 2 * ending(*lang) + if *lang == Lang::Fr { french_endings } else { 0 } + if *lang == Lang::Ca { catalan_past } else { 0 }))
        .max_by_key(|(_, s)| *s);
    let spanish = crate::commands::reads_as_spanish(message);
    // A long text has a few marks of every language: a Spanish contract read as Italian, then French. Read as Spanish,
    // another language must beat Spanish's own words. Catalan shares many of them, so it must beat only those it never
    // writes; in a Catalan app not even those, or a pasted Spanish text decides over the request.
    let spanish_words = score(&["el", "los", "las", "del", "que", "por", "para", "con", "pero", "está", "también", "son", "hay", "muy", "sus", "este", "esta", "cuando", "donde", "como", "una"]);
    match best {
        // Two marks, or one with a letter only that language uses.
        Some((lang, s)) if s >= 2 && !(spanish && s <= match lang { Lang::Ca if catalan_app => 0, Lang::Ca => only_spanish_words, _ => spanish_words }) && !(spanish && lang == Lang::It && s < 3) => lang,
        Some((Lang::Ca, 1)) if lower.contains("ç") || lower.contains("l·l") || lower.contains("à") => Lang::Ca,
        Some((Lang::Pt, 1)) if lower.contains("ã") || lower.contains("õ") => Lang::Pt,
        _ if spanish => Lang::Es,
        // Nothing marks it: the app's own language, unless it reads as everyday English. A short
        // message only: a long text with no mark is English prose.
        _ => match ui {
            Some(lang) if words.len() <= 15 && score(MARKS[0].1) == 0 && !words.iter().any(|w| ENGLISH_EVERYDAY.contains(w)) => lang,
            _ => Lang::En,
        },
    }
}

/// The language to answer a short message in: its own when it shows one, else the
/// chat's ("supprime l'avant-dernière" got "Done: slide 8 is gone." in a French chat,
/// v153, d06, 11-11). `context` is the card or the last reply.
pub fn of_chat(message: &str, context: &str) -> Lang {
    let own = of(message);
    if own != Lang::En {
        return own;
    }
    let lower = format!(" {} ", message.to_lowercase());
    const ENGLISH: &[&str] = &[" the ", " it ", " make ", " please ", " pls ", " more ", " add ", " remove ", " slide ", " and ", " can ", " you ", " this ", " that ", " now ", " with ", " less "];
    if ENGLISH.iter().filter(|w| lower.contains(*w)).count() >= 1 || context.trim().is_empty() {
        return Lang::En;
    }
    of(context)
}

/// The mailbox could not be read: said by the app, never guessed by an engine.
pub fn mail_unreachable_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "No he podido conectar con tu correo ahora mismo, así que no sé qué hay en él. No he cambiado nada. Vuelve a intentarlo en un momento.",
        Lang::Ca => "No he pogut connectar amb el teu correu ara mateix, així que no sé què hi ha. No he canviat res. Torna-ho a provar d'aquí a un moment.",
        Lang::Fr => "Je n'ai pas pu joindre ta boîte mail pour l'instant, donc je ne sais pas ce qu'elle contient. Rien n'a été modifié. Réessaie dans un instant.",
        Lang::Pt => "Não consegui ligar-me ao teu e-mail agora, por isso não sei o que tem. Não mudei nada. Tenta outra vez daqui a pouco.",
        Lang::It => "Non sono riuscito a raggiungere la tua posta in questo momento, quindi non so cosa contiene. Non ho cambiato nulla. Riprova tra un attimo.",
        Lang::De => "Ich konnte dein Postfach gerade nicht erreichen, deshalb weiß ich nicht, was darin ist. Nichts wurde geändert. Versuch es gleich noch einmal.",
        _ => "I couldn't reach your mailbox just now, so I can't tell what's in it. Nothing was changed. Try again in a moment.",
    }
}

/// After a how-to about archiving, unsubscribing or tidying email: the agent can do it.
pub fn mail_offer_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "\n\n*También puedo hacerlo yo en tu correo: dime qué correos (por ejemplo, de quién son) y te enseño exactamente qué haré antes de cambiar nada.*",
        Lang::Ca => "\n\n*També ho puc fer jo al teu correu: digues-me quins correus (per exemple, de qui són) i t'ensenyo exactament què faré abans de canviar res.*",
        Lang::Fr => "\n\n*Je peux aussi le faire pour toi dans ta boîte mail : dis-moi quels e-mails (par exemple, de qui ils viennent) et je te montre exactement ce que je ferai avant de changer quoi que ce soit.*",
        Lang::Pt => "\n\n*Também posso fazer isso por ti no teu e-mail: diz-me quais e-mails (por exemplo, de quem são) e mostro-te exatamente o que vou fazer antes de mudar alguma coisa.*",
        Lang::It => "\n\n*Posso anche farlo io nella tua posta: dimmi quali email (per esempio, da chi arrivano) e ti mostro esattamente cosa farò prima di cambiare qualcosa.*",
        Lang::De => "\n\n*Ich kann das auch für dich in deinem Postfach erledigen: Sag mir, welche E-Mails (zum Beispiel von wem) und ich zeige dir genau, was ich tun werde, bevor sich etwas ändert.*",
        _ => "\n\n*I can also do this for you in your own inbox: tell me which emails (for example, who they're from) and I'll show you exactly what I'll do before anything changes.*",
    }
}

/// What a live search could not check, for the note above an answer from memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unchecked {
    Price,
    Officeholder,
    Other,
}

/// Above an answer from the engine's memory when the live search found nothing it
/// could trust. Only English and Spanish existed, so Catalan and French chats got
/// "Live search did not return a verified result…" in English (Breaker rounds 2-3, 19 Nov).
pub fn live_fallback_note(lang: Lang, what: Unchecked) -> String {
    let (this, price, office) = match lang {
        Lang::Es => ("esto", "el precio actual", "quién ocupa el cargo ahora"),
        Lang::Ca => ("això", "el preu actual", "qui ocupa el càrrec ara"),
        Lang::Fr => ("cela", "le prix actuel", "qui occupe le poste aujourd'hui"),
        Lang::Pt => ("isto", "o preço atual", "quem ocupa o cargo agora"),
        Lang::It => ("questo", "il prezzo attuale", "chi ricopre la carica ora"),
        Lang::De => ("das", "den aktuellen Preis", "wer das Amt gerade innehat"),
        Lang::Nl => ("dit", "de huidige prijs", "wie de functie nu bekleedt"),
        Lang::En => ("this", "the current price", "the current officeholder"),
    };
    let what = match what {
        Unchecked::Price => price,
        Unchecked::Officeholder => office,
        Unchecked::Other => this,
    };
    match lang {
        Lang::Es => format!("No he podido comprobar {what} con la búsqueda en directo, así que la respuesta es de lo que ya sé y puede estar desactualizada."),
        Lang::Ca => format!("No he pogut comprovar {what} amb la cerca en directe, així que la resposta és del que ja sé i pot estar desactualitzada."),
        Lang::Fr => format!("Je n'ai pas pu vérifier {what} avec la recherche en direct : la réponse vient de ce que je sais déjà et peut être dépassée."),
        Lang::Pt => format!("Não consegui verificar {what} com a pesquisa ao vivo, por isso a resposta vem do que já sei e pode estar desatualizada."),
        Lang::It => format!("Non sono riuscito a verificare {what} con la ricerca dal vivo, quindi la risposta viene da ciò che so già e potrebbe non essere aggiornata."),
        Lang::De => format!("Ich konnte {what} mit der Live-Suche nicht prüfen, die Antwort stammt also aus meinem Wissen und kann veraltet sein."),
        Lang::Nl => format!("Ik kon {what} niet controleren met live zoeken, dus het antwoord komt uit wat ik al weet en kan verouderd zijn."),
        Lang::En => format!("I couldn't verify {what} with live search, so the answer below is from my built-in knowledge and may be outdated."),
    }
}

/// What the engine remembers of it is old by the time it is asked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stale {
    Officeholder,
    News,
}

/// The whole reply when a live search found nothing about something that goes stale: no guess, and
/// what to do instead.
pub fn not_guessed(lang: Lang, what: Stale) -> String {
    let office = what == Stale::Officeholder;
    let pick = |holder: &'static str, news: &'static str| if office { holder } else { news };
    match lang {
        Lang::Es => pick(
            "No he podido comprobar quién ocupa este cargo ahora, y prefiero no darte un nombre que puede estar desactualizado. Míralo en la web oficial o vuelve a preguntármelo en unos minutos.",
            "No he podido comprobar las últimas noticias sobre esto, y lo que ya sé puede ser antiguo. Míralo en un medio de noticias o vuelve a preguntármelo en unos minutos.",
        ),
        Lang::Ca => pick(
            "No he pogut comprovar qui ocupa aquest càrrec ara, i prefereixo no donar-te un nom que pot estar desactualitzat. Mira-ho al web oficial o torna-m'ho a preguntar d'aquí a uns minuts.",
            "No he pogut comprovar les últimes notícies sobre això, i el que ja sé pot ser antic. Mira-ho en un mitjà de notícies o torna-m'ho a preguntar d'aquí a uns minuts.",
        ),
        Lang::Fr => pick(
            "Je n'ai pas pu vérifier qui occupe ce poste aujourd'hui, et je préfère ne pas donner un nom peut-être dépassé. Regarde sur le site officiel ou repose-moi la question dans quelques minutes.",
            "Je n'ai pas pu vérifier les dernières nouvelles à ce sujet, et ce que je sais déjà peut être ancien. Regarde sur un site d'actualités ou repose-moi la question dans quelques minutes.",
        ),
        Lang::Pt => pick(
            "Não consegui verificar quem ocupa este cargo agora, e prefiro não dar um nome que pode estar desatualizado. Vê no site oficial ou pergunta-me outra vez daqui a uns minutos.",
            "Não consegui verificar as últimas notícias sobre isto, e o que já sei pode ser antigo. Vê num site de notícias ou pergunta-me outra vez daqui a uns minutos.",
        ),
        Lang::It => pick(
            "Non sono riuscito a verificare chi ricopre questa carica ora, e preferisco non dare un nome che potrebbe non essere aggiornato. Guarda sul sito ufficiale o richiedimelo tra qualche minuto.",
            "Non sono riuscito a verificare le ultime notizie su questo, e quello che so già può essere vecchio. Guarda su un sito di notizie o richiedimelo tra qualche minuto.",
        ),
        Lang::De => pick(
            "Ich konnte mit der Live-Suche nicht prüfen, wer dieses Amt gerade innehat, und nenne lieber keinen Namen, der veraltet sein kann. Schau auf der offiziellen Website nach oder frag mich in ein paar Minuten noch einmal.",
            "Ich konnte mit der Live-Suche nicht prüfen, was es dazu Neues gibt, und was ich schon weiß, kann alt sein. Schau auf einer Nachrichtenseite nach oder frag mich in ein paar Minuten noch einmal.",
        ),
        Lang::Nl => pick(
            "Ik kon niet controleren met live zoeken wie deze functie nu bekleedt, en ik noem liever geen naam die verouderd kan zijn. Kijk op de officiële website of vraag het me over een paar minuten opnieuw.",
            "Ik kon niet controleren met live zoeken wat het laatste nieuws hierover is, en wat ik al weet kan oud zijn. Kijk op een nieuwssite of vraag het me over een paar minuten opnieuw.",
        ),
        Lang::En => pick(
            "I couldn't verify who holds this position now, and I'd rather not give you a name that may be out of date. Check the official website, or ask me again in a few minutes.",
            "I couldn't verify the latest news on this, and what I already know may be old. Check a news site, or ask me again in a few minutes.",
        ),
    }
    .to_string()
}

pub fn is_not_guessed(answer: &str) -> bool {
    let answer = answer.trim();
    [Lang::En, Lang::Es, Lang::Ca, Lang::Fr, Lang::Pt, Lang::It, Lang::De, Lang::Nl]
        .into_iter()
        .any(|lang| [Stale::Officeholder, Stale::News].into_iter().any(|what| answer == not_guessed(lang, what)))
}

/// The source of an answer that has none, asked for: said by the app.
pub fn no_source_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Esa respuesta no tiene fuente: salió de lo que el motor ya sabe, no de una página web, así que compruébala.",
        Lang::Ca => "Aquesta resposta no té font: va sortir del que el motor ja sap, no d'una pàgina web, així que comprova-la.",
        Lang::Fr => "Cette réponse n'a pas de source : elle vient de ce que le moteur sait déjà, pas d'une page web, alors vérifie-la.",
        Lang::Pt => "Essa resposta não tem fonte: veio do que o motor já sabe, não de uma página web, por isso confirma-a.",
        Lang::It => "Quella risposta non ha una fonte: viene da ciò che il motore sa già, non da una pagina web, quindi verificala.",
        Lang::De => "Diese Antwort hat keine Quelle: Sie stammt aus dem, was das Modell schon weiß, nicht von einer Webseite, also prüfe sie.",
        Lang::Nl => "Dat antwoord heeft geen bron: het komt uit wat het model al weet, niet van een webpagina, dus controleer het.",
        Lang::En => "That answer has no source: it came from what the engine already knows, not from a web page, so double-check it.",
    }
}

/// Under an offline answer that needs live facts.
pub fn offline_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "\n\n*GreenCube está sin conexión ahora mismo. Activa el interruptor Online (arriba a la derecha) y vuelve a preguntar para comprobarlo en directo.*",
        Lang::Ca => "\n\n*GreenCube està sense connexió ara mateix. Activa l'interruptor Online (a dalt a la dreta) i torna a preguntar per comprovar-ho en directe.*",
        Lang::Fr => "\n\n*GreenCube est hors ligne pour le moment. Active l'interrupteur Online (en haut à droite) et repose la question pour le vérifier en direct.*",
        Lang::Pt => "\n\n*O GreenCube está offline agora. Liga o botão Online (em cima à direita) e pergunta de novo para verificar ao vivo.*",
        Lang::It => "\n\n*GreenCube è offline in questo momento. Attiva l'interruttore Online (in alto a destra) e chiedi di nuovo per verificarlo dal vivo.*",
        Lang::De => "\n\n*GreenCube ist gerade offline. Schalte Online ein (oben rechts) und frag noch einmal, um es live zu prüfen.*",
        Lang::Nl => "\n\n*GreenCube is nu offline. Zet de schakelaar Online aan (rechtsboven) en vraag het opnieuw om het live te controleren.*",
        Lang::En => "\n\n*GreenCube is offline right now. Turn on the Online switch (top right) and ask again to check it live.*",
    }
}

/// A title as it stands in the middle of a sentence: "a diagram of A right triangle" was offered.
fn inside_a_sentence(title: &str) -> String {
    const ARTICLES: &[&str] = &[
        "A", "An", "The", "Un", "Una", "El", "La", "Los", "Las", "Els", "Les", "Une", "Le", "Um", "Uma", "O", "Os", "As", "Uno", "Il", "Lo", "Ein", "Eine", "Der", "Die", "Das", "Een", "De", "Het",
    ];
    match title.split_once(' ') {
        Some((first, rest)) if ARTICLES.contains(&first) => format!("{} {rest}", first.to_lowercase()),
        _ => title.to_string(),
    }
}

/// Gentle follow-up question when a visual diagram exists for the topic,
/// instead of inserting an unrequested diagram into a normal answer.
pub fn diagram_offer_note(lang: Lang, title: &str) -> String {
    let title = &inside_a_sentence(title.trim());
    match lang {
        Lang::Es => format!("\n\n¿Quieres que te haga un diagrama de {title}?"),
        Lang::Ca => format!("\n\nVols que et faci un diagrama de {title}?"),
        Lang::Fr => format!("\n\nTu veux que je dessine un schéma de {title} ?"),
        Lang::Pt => format!("\n\nQueres que desenhe um diagrama de {title}?"),
        Lang::It => format!("\n\nVuoi che disegni un diagramma di {title}?"),
        Lang::De => format!("\n\nSoll ich dir ein Diagramm zu {title} zeichnen?"),
        Lang::Nl => format!("\n\nZal ik een diagram van {title} voor je tekenen?"),
        Lang::En => format!("\n\nWould you like me to draw a diagram of {title}?"),
    }
}

/// Whether an assistant reply ended with our diagram offer line.
pub fn is_diagram_offer(reply: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "Would you like me to draw a diagram of ",
        "¿Quieres que te haga un diagrama de ",
        "Vols que et faci un diagrama de ",
        "Tu veux que je dessine un schéma de ",
        "Queres que desenhe um diagrama de ",
        "Vuoi che disegni un diagramma di ",
        "Soll ich dir ein Diagramm zu ",
        "Zal ik een diagram van ",
    ];
    PREFIXES.iter().any(|p| reply.contains(p))
}

/// Short disclaimer under a generated card (slides, quiz, flashcards, diagram, document).
pub fn verify_card_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "\n\n---\n\n*⚠️ Generado por IA: revisa cualquier dato importante antes de usarlo.*",
        Lang::Ca => "\n\n---\n\n*⚠️ Generat per IA: revisa qualsevol dada important abans d'usar-la.*",
        Lang::Fr => "\n\n---\n\n*⚠️ Généré par IA : vérifie les informations importantes avant de t'y fier.*",
        Lang::Pt => "\n\n---\n\n*⚠️ Gerado por IA: confirma qualquer informação importante antes de usar.*",
        Lang::It => "\n\n---\n\n*⚠️ Generato da IA: controlla i dati importanti prima di usarli.*",
        Lang::De => "\n\n---\n\n*⚠️ KI-generiert: Prüfe wichtige Angaben, bevor du dich darauf verlässt.*",
        Lang::Nl => "\n\n---\n\n*⚠️ Door AI gemaakt: controleer belangrijke gegevens voordat je ze gebruikt.*",
        Lang::En => "\n\n---\n\n*⚠️ AI-generated: double-check anything you'll rely on.*",
    }
}

/// Under an unchecked live figure when the lookup failed too.
pub fn estimate_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "\n\n*Esto es una estimación: no he podido comprobarlo en directo.*",
        Lang::Ca => "\n\n*Això és una estimació: no ho he pogut comprovar en directe.*",
        Lang::Fr => "\n\n*C'est une estimation : je n'ai pas pu le vérifier en direct.*",
        Lang::Pt => "\n\n*Isto é uma estimativa: não consegui verificar ao vivo.*",
        Lang::It => "\n\n*Questa è una stima: non sono riuscito a verificarla dal vivo.*",
        Lang::De => "\n\n*Das ist eine Schätzung: Ich konnte es nicht live prüfen.*",
        Lang::Nl => "\n\n*Dit is een schatting: ik kon het niet live controleren.*",
        Lang::En => "\n\n*This is an estimate — I couldn't check it live.*",
    }
}

/// Under a deck made with Online off: honest about where its facts come from,
/// and what turning Online on changes (the topic is then read from Wikipedia and web pages).
pub fn offline_deck_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "\n\n*Hecha sin conexión, con lo que el motor ya sabe: revisa nombres, fechas y cifras. Con Online activado (arriba a la derecha), la presentación se hace con Wikipedia y páginas web.*",
        Lang::Ca => "\n\n*Feta sense connexió, amb el que el motor ja sap: revisa noms, dates i xifres. Amb Online activat (a dalt a la dreta), la presentació es fa amb la Viquipèdia i pàgines web.*",
        Lang::Fr => "\n\n*Faite hors ligne, avec ce que le moteur sait déjà : vérifie les noms, les dates et les chiffres. Avec Online activé (en haut à droite), la présentation est faite avec Wikipédia et des pages web.*",
        Lang::Pt => "\n\n*Feita offline, com o que o motor já sabe: confere nomes, datas e números. Com o Online ligado (em cima à direita), a apresentação é feita com a Wikipédia e páginas web.*",
        Lang::It => "\n\n*Fatta offline, con quello che il motore sa già: controlla nomi, date e numeri. Con Online attivo (in alto a destra), la presentazione si basa su Wikipedia e pagine web.*",
        Lang::De => "\n\n*Offline erstellt, aus dem, was die Engine schon weiß: Prüfe Namen, Daten und Zahlen. Mit Online (oben rechts) wird die Präsentation aus Wikipedia und Webseiten erstellt.*",
        Lang::Nl => "\n\n*Offline gemaakt, met wat de engine al weet: controleer namen, data en cijfers. Met Online aan (rechtsboven) wordt de presentatie gemaakt op basis van Wikipedia en webpagina's.*",
        Lang::En => "\n\n*Made offline, from what the engine already knows: check names, dates and numbers. With Online on (top right), the deck is built from Wikipedia and web pages.*",
    }
}

/// Under a deck made with Online on when no page on the topic could be read: the facts are the
/// engine's own (a deck on the April 2025 blackout said nothing about where its facts came from,
/// online decks, 15 Nov).
pub fn no_sources_deck_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "

*No he podido leer ninguna página sobre este tema, así que está hecha con lo que el motor ya sabe: revisa nombres, fechas y cifras.*",
        Lang::Ca => "

*No he pogut llegir cap pàgina sobre aquest tema, així que està feta amb el que el motor ja sap: revisa noms, dates i xifres.*",
        Lang::Fr => "

*Je n'ai pu lire aucune page sur ce sujet, elle est donc faite avec ce que le moteur sait déjà : vérifie les noms, les dates et les chiffres.*",
        Lang::Pt => "

*Não consegui ler nenhuma página sobre este tema, por isso foi feita com o que o motor já sabe: confere nomes, datas e números.*",
        Lang::It => "

*Non sono riuscito a leggere nessuna pagina su questo tema, quindi è fatta con quello che il motore sa già: controlla nomi, date e numeri.*",
        Lang::De => "

*Ich konnte keine Seite zu diesem Thema lesen, daher stammt sie aus dem, was die Engine schon weiß: Prüfe Namen, Daten und Zahlen.*",
        Lang::Nl => "

*Ik kon geen pagina over dit onderwerp lezen, dus hij is gemaakt met wat de engine al weet: controleer namen, data en cijfers.*",
        Lang::En => "

*No page on this topic could be read, so it is made from what the engine already knows: check names, dates and numbers.*",
    }
}

/// Under a deck built from Wikipedia: where its facts came from.
pub fn wikipedia_deck_note(lang: Lang, title: &str, url: &str) -> String {
    let lead = match lang {
        Lang::Es => "Datos de Wikipedia",
        Lang::Ca => "Dades de la Viquipèdia",
        Lang::Fr => "Faits tirés de Wikipédia",
        Lang::Pt => "Dados da Wikipédia",
        Lang::It => "Dati da Wikipedia",
        Lang::De => "Fakten aus Wikipedia",
        Lang::Nl => "Feiten uit Wikipedia",
        Lang::En => "Facts from Wikipedia",
    };
    format!("\n\n*{lead}: [{title}]({url})*")
}

/// Under a deck built from several sources: every one of them, linked.
pub fn sources_deck_note(lang: Lang, sources: &[(String, String)]) -> String {
    let lead = match lang {
        Lang::Es => "Fuentes",
        Lang::Ca => "Fonts",
        Lang::Fr => "Sources",
        Lang::Pt => "Fontes",
        Lang::It => "Fonti",
        Lang::De => "Quellen",
        Lang::Nl => "Bronnen",
        Lang::En => "Sources",
    };
    let list = sources.iter().map(|(title, url)| format!("[{}]({url})", title.replace(['[', ']'], ""))).collect::<Vec<_>>().join(" · ");
    format!("\n\n*{lead}: {list}*")
}

/// When a change to a card could not be made.
pub fn change_failed_note(lang: Lang, kind: &str) -> String {
    match lang {
        Lang::Es => "No he podido aplicar ese cambio, así que esto es lo que hay ahora. Dime el cambio otra vez y lo reescribo.".to_string(),
        Lang::Ca => "No he pogut aplicar aquest canvi, així que això és el que hi ha ara. Torna'm a dir el canvi i ho reescric.".to_string(),
        Lang::Fr => "Je n'ai pas pu appliquer ce changement, voici donc la version actuelle. Redis-moi le changement et je le réécris.".to_string(),
        Lang::Pt => "Não consegui aplicar essa alteração, por isso fica como está. Diz-me a alteração outra vez e eu reescrevo.".to_string(),
        Lang::It => "Non sono riuscito ad applicare questa modifica, quindi ecco la versione attuale. Ripetimi la modifica e la riscrivo.".to_string(),
        Lang::De => "Ich konnte diese Änderung nicht übernehmen, deshalb bleibt es so. Sag mir die Änderung noch einmal, dann schreibe ich es neu.".to_string(),
        Lang::Nl => "Ik kon die wijziging niet doorvoeren, dus het blijft zoals het is. Zeg de wijziging nog eens en ik schrijf het opnieuw.".to_string(),
        Lang::En => format!("I could not make that change stick, so this is the {kind} as it stands. Tell me the change again and I will rewrite it."),
    }
}

/// The language's name in English, for a note to the engine.
pub fn name_of(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Spanish",
        Lang::Ca => "Catalan",
        Lang::Fr => "French",
        Lang::Pt => "Portuguese",
        Lang::It => "Italian",
        Lang::De => "German",
        Lang::Nl => "Dutch",
        Lang::En => "English",
    }
}

/// Said when a paragraph was put into the document by code.
pub fn paragraph_added_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Hecho: he añadido el párrafo y el resto queda igual.",
        Lang::Ca => "Fet: he afegit el paràgraf i la resta queda igual.",
        Lang::Fr => "C'est fait : j'ai ajouté le paragraphe, le reste ne change pas.",
        Lang::Pt => "Feito: acrescentei o parágrafo e o resto fica igual.",
        Lang::It => "Fatto: ho aggiunto il paragrafo, il resto resta uguale.",
        Lang::De => "Erledigt: Der Absatz ist drin, der Rest bleibt gleich.",
        Lang::Nl => "Klaar: de alinea staat erin en de rest blijft hetzelfde.",
        Lang::En => "Done: the paragraph is in, and the rest is unchanged.",
    }
}

/// Said when a named item was removed by code.
/// "Coloured red: La Terreur, Bastille." under a drawing the app coloured. The
/// engine's own words said it could not colour, beside the coloured drawing (11-12).
pub fn coloured_note(lang: Lang, colour: &str, parts: &[String]) -> String {
    let name = |en: &'static str, es: &'static str, ca: &'static str, fr: &'static str, pt: &'static str, it: &'static str, de: &'static str, nl: &'static str| match lang {
        Lang::En => en,
        Lang::Es => es,
        Lang::Ca => ca,
        Lang::Fr => fr,
        Lang::Pt => pt,
        Lang::It => it,
        Lang::De => de,
        Lang::Nl => nl,
    };
    let colour_word = match colour {
        "red" => name("red", "rojo", "vermell", "rouge", "vermelho", "rosso", "rot", "rood"),
        "orange" => name("orange", "naranja", "taronja", "orange", "laranja", "arancione", "orange", "oranje"),
        "yellow" => name("yellow", "amarillo", "groc", "jaune", "amarelo", "giallo", "gelb", "geel"),
        "green" => name("green", "verde", "verd", "vert", "verde", "verde", "grün", "groen"),
        "blue" => name("blue", "azul", "blau", "bleu", "azul", "blu", "blau", "blauw"),
        "purple" => name("purple", "morado", "lila", "violet", "roxo", "viola", "lila", "paars"),
        "pink" => name("pink", "rosa", "rosa", "rose", "rosa", "rosa", "rosa", "roze"),
        _ => name("grey", "gris", "gris", "gris", "cinza", "grigio", "grau", "grijs"),
    };
    let list = parts.join(", ");
    match lang {
        Lang::En => format!("Coloured {colour_word}: {list}."),
        Lang::Es => format!("Puesto en {colour_word}: {list}."),
        Lang::Ca => format!("Posat en {colour_word}: {list}."),
        Lang::Fr => format!("Mis en {colour_word} : {list}."),
        Lang::Pt => format!("Colocado em {colour_word}: {list}."),
        Lang::It => format!("Colorato di {colour_word}: {list}."),
        Lang::De => format!("{} markiert: {list}.", capitalised(colour_word)),
        Lang::Nl => format!("{} gemaakt: {list}.", capitalised(colour_word)),
    }
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

pub fn removed_note(lang: Lang, kind: &str, n: usize) -> String {
    let (es, ca, fr, pt, it, de, nl, en) = match kind {
        "quiz" => ("la pregunta", "la pregunta", "la question", "a pergunta", "la domanda", "Frage", "vraag", "question"),
        "flashcards" => ("la tarjeta", "la targeta", "la carte", "o cartão", "la carta", "Karte", "kaart", "card"),
        _ => ("la diapositiva", "la diapositiva", "la diapo", "o slide", "la slide", "Folie", "dia", "slide"),
    };
    match lang {
        Lang::Es => format!("Hecho: he quitado {es} {n}."),
        Lang::Ca => format!("Fet: he tret {ca} {n}."),
        Lang::Fr => format!("C'est fait : j'ai retiré {fr} {n}."),
        Lang::Pt => format!("Feito: tirei {pt} {n}."),
        Lang::It => format!("Fatto: ho tolto {it} {n}."),
        Lang::De => format!("Erledigt: {de} {n} ist entfernt."),
        Lang::Nl => format!("Klaar: {nl} {n} is weg."),
        Lang::En => format!("Done: {en} {n} is gone."),
    }
}

/// Several removed at once, in one sentence: "quita las 3 ultimas" got "Hecho: he quitado la tarjeta 8. Hecho: he
/// quitado la tarjeta 9. Hecho: ...".
pub fn removed_many_note(lang: Lang, kind: &str, numbers: &[usize]) -> String {
    if numbers.len() < 2 {
        return numbers.first().map(|n| removed_note(lang, kind, *n)).unwrap_or_default();
    }
    let list = |and: &str| {
        let (last, rest) = numbers.split_last().unwrap();
        format!("{} {and} {last}", rest.iter().map(usize::to_string).collect::<Vec<_>>().join(", "))
    };
    let (es, ca, en) = match kind {
        "quiz" => ("las preguntas", "les preguntes", "questions"),
        "flashcards" => ("las tarjetas", "les targetes", "cards"),
        _ => ("las diapositivas", "les diapositives", "slides"),
    };
    match lang {
        Lang::Es => format!("Hecho: he quitado {es} {}.", list("y")),
        Lang::Ca => format!("Fet: he tret {ca} {}.", list("i")),
        Lang::En => format!("Done: {en} {} are gone.", list("and")),
        other => numbers.iter().map(|n| removed_note(other, kind, *n)).collect::<Vec<_>>().join(" "),
    }
}

/// Said when an addition came out empty.
/// Said when the engine's rewrite of a card lost most of it: the card stays as it was.
/// A card's rewrite that came out broken: the card stays as it was (Qwen looped on "make them
/// harder" and the screen said "That card came out broken", Breaker R8-16, 20 Nov).
pub fn kept_broken_rewrite_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "El cambio me ha salido roto, así que dejo la tarjeta como estaba. Pídemelo otra vez.",
        Lang::Ca => "El canvi m'ha sortit trencat, així que deixo la targeta com estava. Torna-m'ho a demanar.",
        Lang::Fr => "La modification est sortie cassée, donc je laisse la carte comme avant. Redemande-moi.",
        Lang::Pt => "A alteração saiu estragada, por isso deixo o cartão como estava. Pede-me outra vez.",
        Lang::It => "La modifica è venuta male, quindi lascio la scheda com'era. Chiedimelo di nuovo.",
        Lang::De => "Die Änderung ist kaputt herausgekommen, also bleibt die Karte wie vorher. Frag mich noch einmal.",
        Lang::Nl => "De wijziging kwam kapot uit, dus de kaart blijft zoals hij was. Vraag het me nog eens.",
        _ => "The change came out broken, so the card stays as it was. Ask me again.",
    }
}

pub fn kept_card_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "No he podido hacer ese cambio sin perder casi todo el contenido, así que lo dejo como estaba. Pídemelo otra vez, quizá con más detalle.",
        Lang::Ca => "No he pogut fer aquest canvi sense perdre gairebé tot el contingut, així que ho deixo com estava. Torna-m'ho a demanar, potser amb més detall.",
        Lang::Fr => "Je n'ai pas pu faire ce changement sans perdre presque tout le contenu, donc je le laisse comme avant. Redemande-moi, peut-être avec plus de détails.",
        Lang::Pt => "Não consegui fazer essa alteração sem perder quase todo o conteúdo, por isso deixo como estava. Pede-me outra vez, talvez com mais detalhe.",
        Lang::It => "Non sono riuscito a fare questa modifica senza perdere quasi tutto il contenuto, quindi lo lascio com'era. Chiedimelo di nuovo, magari con più dettagli.",
        Lang::De => "Ich konnte diese Änderung nicht machen, ohne fast den ganzen Inhalt zu verlieren, also bleibt es wie vorher. Frag mich noch einmal, vielleicht genauer.",
        Lang::Nl => "Ik kon die wijziging niet maken zonder bijna alles kwijt te raken, dus het blijft zoals het was. Vraag het me nog eens, misschien met meer details.",
        Lang::En => "I couldn't make that change without losing most of it, so I've kept it as it was. Ask me again, maybe with a bit more detail.",
    }
}

pub fn nothing_added_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "No he conseguido añadir nada nuevo esta vez, así que queda como estaba. Pídemelo otra vez con otras palabras.",
        Lang::Ca => "Aquesta vegada no he aconseguit afegir res de nou, així que queda com estava. Torna-m'ho a demanar amb altres paraules.",
        Lang::Fr => "Je n'ai rien pu ajouter de nouveau cette fois, donc ça reste comme avant. Redemande-moi avec d'autres mots.",
        Lang::Pt => "Desta vez não consegui acrescentar nada novo, por isso fica como estava. Pede-me outra vez com outras palavras.",
        Lang::It => "Questa volta non sono riuscito ad aggiungere niente di nuovo, quindi resta com'era. Chiedimelo di nuovo con altre parole.",
        Lang::De => "Diesmal konnte ich nichts Neues hinzufügen, es bleibt also wie vorher. Frag mich noch einmal mit anderen Worten.",
        Lang::Nl => "Deze keer kon ik niets nieuws toevoegen, dus het blijft zoals het was. Vraag het me nog eens met andere woorden.",
        Lang::En => "I couldn't add anything new this time, so it's as it was. Ask me again in other words.",
    }
}

/// Said when code took text off every slide.
pub fn less_text_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Hecho: menos texto en cada diapositiva, como mucho tres puntos.",
        Lang::Ca => "Fet: menys text a cada diapositiva, com a molt tres punts.",
        Lang::Fr => "C'est fait : moins de texte sur chaque diapo, trois points au plus.",
        Lang::Pt => "Feito: menos texto em cada slide, no máximo três pontos.",
        Lang::It => "Fatto: meno testo in ogni slide, al massimo tre punti.",
        Lang::De => "Erledigt: weniger Text auf jeder Folie, höchstens drei Punkte.",
        Lang::Nl => "Klaar: minder tekst op elke dia, hooguit drie punten.",
        Lang::En => "Done: less text on every slide, three points at most.",
    }
}

/// "why are you showing me my files??" with no file shown or read in the chat.
pub fn no_files_shown_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "No he mostrado ni leído ningún archivo tuyo en este chat. GreenCube solo busca o abre tus archivos cuando se lo pides.",
        Lang::Ca => "No he mostrat ni llegit cap fitxer teu en aquest xat. GreenCube només busca o obre els teus fitxers quan li ho demanes.",
        _ => "I haven't shown or read any of your files in this chat. GreenCube only finds or opens your files when you ask it to.",
    }
}

/// "sigue", "continue" under a document that is already whole: said by code. The engine wrote the same essay again
/// under "He añadido una sección de conclusiones".
pub fn document_complete_note(lang: Lang, words: usize) -> String {
    match lang {
        Lang::Es => format!("El texto ya está completo ({words} palabras). Dime qué añado, por ejemplo otra sección, ejemplos o un final más largo, o cuántas palabras quieres, y lo cambio."),
        Lang::Ca => format!("El text ja és complet ({words} paraules). Digues-me què hi afegeixo, per exemple una altra secció, exemples o un final més llarg, o quantes paraules vols, i el canvio."),
        Lang::Fr => format!("Le texte est déjà complet ({words} mots). Dis-moi quoi ajouter, par exemple une autre partie, des exemples ou une fin plus longue, ou combien de mots tu veux."),
        Lang::Pt => format!("O texto já está completo ({words} palavras). Diz-me o que acrescento, por exemplo outra secção, exemplos ou um final mais longo, ou quantas palavras queres."),
        Lang::It => format!("Il testo è già completo ({words} parole). Dimmi cosa aggiungere, per esempio un'altra sezione, esempi o un finale più lungo, o quante parole vuoi."),
        Lang::De => format!("Der Text ist schon vollständig ({words} Wörter). Sag mir, was dazukommen soll, zum Beispiel ein weiterer Abschnitt, Beispiele oder ein längerer Schluss, oder wie viele Wörter."),
        Lang::Nl => format!("De tekst is al compleet ({words} woorden). Zeg wat ik moet toevoegen, bijvoorbeeld een extra deel, voorbeelden of een langer slot, of hoeveel woorden je wilt."),
        Lang::En => format!("The text is already complete ({words} words). Tell me what to add, for example another section, examples or a longer ending, or how many words you want, and I'll change it."),
    }
}

/// "why is it so short thats not 500" with 492 there: the count, by code. The engine said "I expanded the essay" and
/// wrote nothing.
pub fn length_close_note(lang: Lang, have: usize, asked: usize) -> String {
    match lang {
        Lang::Es => format!("Tiene {have} palabras, cerca de las {asked} que pediste. Si lo quieres más largo, dime cuántas palabras."),
        Lang::Ca => format!("Té {have} paraules, a prop de les {asked} que demanaves. Si el vols més llarg, digues-me quantes paraules."),
        Lang::Fr => format!("Il fait {have} mots, proche des {asked} demandés. Si tu le veux plus long, dis-moi combien de mots."),
        Lang::Pt => format!("Tem {have} palavras, perto das {asked} que pediste. Se o quiseres mais longo, diz-me quantas palavras."),
        Lang::It => format!("Ha {have} parole, vicino alle {asked} richieste. Se lo vuoi più lungo, dimmi quante parole."),
        Lang::De => format!("Er hat {have} Wörter, nah an den {asked} gewünschten. Wenn er länger sein soll, sag mir wie viele Wörter."),
        Lang::Nl => format!("Het heeft {have} woorden, dicht bij de {asked} gevraagde. Wil je het langer, zeg dan hoeveel woorden."),
        Lang::En => format!("It has {have} words, close to the {asked} you asked for. If you want it longer, tell me how many words."),
    }
}

/// A length the document already has: kept as it is, by code.
pub fn length_already_note(lang: Lang, have: usize, asked: usize, ceiling: bool) -> String {
    if ceiling {
        return match lang {
            Lang::Es => format!("Tiene {have} palabras, ya dentro de las {asked}, así que lo he dejado igual."),
            Lang::Ca => format!("Té {have} paraules, ja dins de les {asked}, així que l'he deixat igual."),
            Lang::Fr => format!("Il fait {have} mots, déjà sous les {asked}, donc je l'ai laissé tel quel."),
            Lang::Pt => format!("Tem {have} palavras, já dentro das {asked}, por isso deixei-o como está."),
            Lang::It => format!("Ha {have} parole, già entro le {asked}, quindi l'ho lasciato così."),
            Lang::De => format!("Er hat {have} Wörter, schon unter {asked}, also habe ich ihn so gelassen."),
            Lang::Nl => format!("Het heeft {have} woorden, al binnen de {asked}, dus ik heb het zo gelaten."),
            Lang::En => format!("It has {have} words, already within {asked}, so I kept it as it is."),
        };
    }
    match lang {
        Lang::Es => format!("Tiene {have} palabras, así que ya cuenta como {asked}: los límites de palabras permiten unas pocas de más o de menos. Lo he dejado igual, porque reescribirlo entero para llegar justo a {asked} lo cambiaría. Si lo quieres más largo, dime qué añado."),
        Lang::Ca => format!("Té {have} paraules, així que ja compta com a {asked}: els límits de paraules en permeten unes quantes de més o de menys. L'he deixat igual, perquè reescriure'l sencer per arribar just a {asked} el canviaria. Si el vols més llarg, digues-me què hi afegeixo."),
        Lang::Fr => format!("Il fait {have} mots, donc il compte déjà comme {asked} : une limite de mots en permet quelques-uns de plus ou de moins. Je l'ai laissé tel quel, car le réécrire en entier pour tomber pile sur {asked} le changerait. Si tu le veux plus long, dis-moi quoi ajouter."),
        Lang::Pt => format!("Tem {have} palavras, por isso já conta como {asked}: os limites de palavras permitem algumas a mais ou a menos. Deixei-o como está, porque reescrevê-lo todo para chegar exatamente a {asked} iria mudá-lo. Se o quiseres mais longo, diz-me o que acrescentar."),
        Lang::It => format!("Ha {have} parole, quindi conta già come {asked}: i limiti di parole ne permettono qualcuna in più o in meno. L'ho lasciato così, perché riscriverlo tutto per arrivare esattamente a {asked} lo cambierebbe. Se lo vuoi più lungo, dimmi cosa aggiungere."),
        Lang::De => format!("Er hat {have} Wörter und zählt damit schon als {asked}: Wortgrenzen erlauben ein paar mehr oder weniger. Ich habe ihn so gelassen, denn ihn ganz neu zu schreiben, um genau {asked} zu treffen, würde ihn verändern. Wenn er länger sein soll, sag mir, was ich ergänzen soll."),
        Lang::Nl => format!("Het heeft {have} woorden, dus het telt al als {asked}: woordlimieten staan er een paar meer of minder toe. Ik heb het zo gelaten, want het helemaal herschrijven om precies op {asked} uit te komen zou het veranderen. Wil je het langer, zeg dan wat ik moet toevoegen."),
        Lang::En => format!("It has {have} words, so it already counts as {asked}: word limits allow a few either way. I kept it as it is, because rewriting the whole text to land on exactly {asked} would change it. If you want it longer, tell me what to add."),
    }
}

/// A reply that said it changed a file: the app changes no file's words. "I have added milk to `shopping list.txt`"
/// with milk already on it.
pub fn file_unchanged_note(lang: Lang, name: &str) -> String {
    let named;
    let name = if name.trim().is_empty() {
        named = match lang {
            Lang::Es => "el archivo",
            Lang::Ca => "el fitxer",
            Lang::Fr => "le fichier",
            Lang::Pt => "o ficheiro",
            Lang::It => "il file",
            Lang::De => "die Datei",
            Lang::Nl => "het bestand",
            Lang::En => "the file",
        };
        named
    } else {
        name
    };
    match lang {
        Lang::Es => format!("Todavía no puedo cambiar lo que pone en tus archivos, así que {name} sigue igual. Puedo leértelo, o escribir aquí la versión nueva para que la pegues."),
        Lang::Ca => format!("Encara no puc canviar el que diuen els teus fitxers, així que {name} continua igual. Te'l puc llegir, o escriure aquí la versió nova perquè l'enganxis."),
        Lang::Fr => format!("Je ne peux pas encore modifier le contenu de tes fichiers, donc {name} n'a pas changé. Je peux te le lire, ou écrire ici la nouvelle version à coller."),
        Lang::Pt => format!("Ainda não consigo mudar o conteúdo dos teus ficheiros, por isso {name} ficou igual. Posso lê-lo, ou escrever aqui a versão nova para colares."),
        Lang::It => format!("Non posso ancora cambiare il contenuto dei tuoi file, quindi {name} è rimasto uguale. Posso leggertelo, o scrivere qui la versione nuova da incollare."),
        Lang::De => format!("Ich kann den Inhalt deiner Dateien noch nicht ändern, {name} ist also unverändert. Ich kann es dir vorlesen oder die neue Fassung hier zum Einfügen schreiben."),
        Lang::Nl => format!("Ik kan de inhoud van je bestanden nog niet veranderen, dus {name} is hetzelfde gebleven. Ik kan het voorlezen, of hier de nieuwe versie schrijven om te plakken."),
        Lang::En => format!("I can't change what's in your files yet, so {name} is as it was. I can read it to you, or write the new version here for you to paste in."),
    }
}

/// Said when writing shown in the chat is made a document by code, word for word.
pub fn made_a_document_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Aquí lo tienes como documento: ábrelo para guardarlo en Word o imprimirlo.",
        Lang::Ca => "Aquí el tens com a document: obre'l per desar-lo en Word o imprimir-lo.",
        Lang::Fr => "Le voici en document : ouvre-le pour l'enregistrer en Word ou l'imprimer.",
        Lang::Pt => "Aqui está como documento: abre-o para o guardar em Word ou imprimir.",
        Lang::It => "Eccolo come documento: aprilo per salvarlo in Word o stamparlo.",
        Lang::De => "Hier ist es als Dokument: Öffne es, um es als Word zu speichern oder zu drucken.",
        Lang::Nl => "Hier is het als document: open het om het als Word op te slaan of af te drukken.",
        Lang::En => "Here it is as a document: open it to save it as Word or print it.",
    }
}

/// "count the words": the document's words, counted by code. The engine said "approximately 380" of an essay of 492.
/// "why is it so long now": the count, and how to change it.
pub fn length_why_note(lang: Lang, words: usize) -> String {
    match lang {
        Lang::Es => format!("Tiene {words} palabras. Si lo quieres más corto o más largo, dime cuántas palabras y lo cambio."),
        Lang::Ca => format!("Té {words} paraules. Si el vols més curt o més llarg, digues-me quantes paraules i el canvio."),
        Lang::Fr => format!("Il fait {words} mots. Si tu le veux plus court ou plus long, dis-moi combien de mots et je le change."),
        Lang::Pt => format!("Tem {words} palavras. Se o quiseres mais curto ou mais longo, diz-me quantas palavras e eu mudo."),
        Lang::It => format!("Ha {words} parole. Se lo vuoi più corto o più lungo, dimmi quante parole e lo cambio."),
        Lang::De => format!("Er hat {words} Wörter. Wenn er kürzer oder länger sein soll, sag mir wie viele Wörter, und ich ändere ihn."),
        Lang::Nl => format!("Het heeft {words} woorden. Wil je het korter of langer, zeg dan hoeveel woorden en ik pas het aan."),
        Lang::En => format!("It has {words} words. If you want it shorter or longer, tell me how many words and I'll change it."),
    }
}

pub fn word_count_note(lang: Lang, words: usize) -> String {
    match lang {
        Lang::Es => format!("Tiene {words} palabras."),
        Lang::Ca => format!("Té {words} paraules."),
        Lang::Fr => format!("Il fait {words} mots."),
        Lang::Pt => format!("Tem {words} palavras."),
        Lang::It => format!("Ha {words} parole."),
        Lang::De => format!("Er hat {words} Wörter."),
        Lang::Nl => format!("Het heeft {words} woorden."),
        Lang::En => format!("It has {words} words."),
    }
}

/// Said when two items were swapped by code.
pub fn swapped_note(lang: Lang, kind: &str, a: usize, b: usize) -> String {
    let (es, en) = match kind {
        "quiz" => ("las preguntas", "questions"),
        "flashcards" => ("las tarjetas", "cards"),
        _ => ("las diapositivas", "slides"),
    };
    match lang {
        Lang::Es => format!("Hecho: he cambiado de orden {es} {a} y {b}."),
        Lang::Ca => format!("Fet: he canviat d'ordre la {a} i la {b}."),
        Lang::Fr => format!("C'est fait : j'ai échangé la {a} et la {b}."),
        Lang::Pt => format!("Feito: troquei a {a} e a {b} de lugar."),
        Lang::It => format!("Fatto: ho scambiato la {a} e la {b}."),
        Lang::De => format!("Erledigt: {a} und {b} sind getauscht."),
        Lang::Nl => format!("Klaar: {a} en {b} zijn omgewisseld."),
        Lang::En => format!("Done: {en} {a} and {b} are swapped."),
    }
}

/// Said when a limit asked for is already met ("7 slides max" with 5 there).
pub fn limit_met_note(lang: Lang, have: usize, max: usize) -> String {
    match lang {
        Lang::Es => format!("Ya tiene {have} diapositivas, dentro del máximo de {max}, así que la dejo como está."),
        Lang::Ca => format!("Ja té {have} diapositives, dins del màxim de {max}, així que la deixo com està."),
        Lang::Fr => format!("Elle a déjà {have} diapos, sous le maximum de {max}, donc je la laisse telle quelle."),
        Lang::Pt => format!("Já tem {have} slides, dentro do máximo de {max}, por isso fica como está."),
        Lang::It => format!("Ha già {have} slide, entro il massimo di {max}, quindi la lascio così."),
        Lang::De => format!("Sie hat schon {have} Folien, innerhalb von höchstens {max}, also bleibt sie so."),
        Lang::Nl => format!("Er zijn al {have} dia's, binnen je maximum van {max}, dus ik laat het zo."),
        Lang::En => format!("It already has {have} slides, within your {max} maximum, so I've left it as it is."),
    }
}

/// Said when the flashcards were turned over by code.
pub fn flipped_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Les he dado la vuelta: ahora lo que estaba detrás va delante.",
        Lang::Ca => "Les he girat: ara el que hi havia darrere va davant.",
        Lang::Fr => "Je les ai retournées : ce qui était au dos est maintenant devant.",
        Lang::Pt => "Virei-os: o que estava atrás agora está à frente.",
        Lang::It => "Le ho girate: ora quello che era sul retro è davanti.",
        Lang::De => "Ich habe sie umgedreht: Was hinten stand, steht jetzt vorne.",
        Lang::Nl => "Omgedraaid: wat achterop stond, staat nu voorop.",
        Lang::En => "Flipped: what was on the back is now on the front.",
    }
}

/// Said instead of an empty reply: the engine wrote nothing usable (a card it
/// looped on and that was cut, then dropped). Empty bubbles were seen after
/// "trop facile, plus dur" and a Catalan letter (blind conversations, 11-11).
pub fn empty_reply_note(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "No he conseguido escribir una respuesta esta vez. Pídemelo otra vez, quizá con otras palabras.",
        Lang::Ca => "Aquesta vegada no he aconseguit escriure una resposta. Torna-m'ho a demanar, potser amb altres paraules.",
        Lang::Fr => "Je n'ai pas réussi à écrire une réponse cette fois. Redemande-moi, peut-être avec d'autres mots.",
        Lang::Pt => "Desta vez não consegui escrever uma resposta. Pede-me outra vez, talvez com outras palavras.",
        Lang::It => "Questa volta non sono riuscito a scrivere una risposta. Chiedimelo di nuovo, magari con altre parole.",
        Lang::De => "Diesmal konnte ich keine Antwort schreiben. Frag mich noch einmal, vielleicht mit anderen Worten.",
        Lang::Nl => "Deze keer kon ik geen antwoord schrijven. Vraag het me nog eens, misschien met andere woorden.",
        Lang::En => "I couldn't write an answer this time. Ask me again, maybe in other words.",
    }
}

/// Wikipedia's language code for a lookup in the person's language.
pub fn wiki_code(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "es",
        Lang::Ca => "ca",
        Lang::Fr => "fr",
        Lang::Pt => "pt",
        Lang::It => "it",
        Lang::De => "de",
        Lang::Nl => "nl",
        Lang::En => "en",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offered_drawing_is_named_inside_the_sentence() {
        assert_eq!(diagram_offer_note(Lang::En, "A right triangle").trim(), "Would you like me to draw a diagram of a right triangle?");
        assert_eq!(diagram_offer_note(Lang::Ca, "Un triangle rectangle").trim(), "Vols que et faci un diagrama de un triangle rectangle?");
        assert!(diagram_offer_note(Lang::En, "DNA replication").contains("of DNA replication?"));
    }

    #[test]
    fn spanish_past_tenses_are_not_catalan_nouns() {
        for spanish in [
            "¿En qué año falleció la autora de este libro?",
            "¿Quién la conoció antes de la guerra?",
            "¿Por qué desapareció el barco y cuándo apareció?",
            "¿Cuándo se estableció la primera colonia?",
        ] {
            assert_eq!(of_in(spanish, None), Lang::Es, "{spanish}");
        }
        assert_ne!(of_in("Benefició a los agricultores", None), Lang::Ca);
        assert_eq!(of_in("creció mucho", Some(Lang::Es)), Lang::Es);
        for catalan in [
            "explica la situació econòmica del país",
            "resumeix l'edició d'aquest diari",
            "una introducció curta sobre la nutrició",
            "corregeix la redacció",
            "compara les dues opcions i les seves condicions",
        ] {
            assert_eq!(of_in(catalan, None), Lang::Ca, "{catalan}");
        }
        for catalan in ["la posició de cada peça", "escriu aquest text més curt: Los pedidos salen por la mañana y llegan muy tarde."] {
            assert_eq!(of_in(catalan, Some(Lang::Ca)), Lang::Ca, "{catalan}");
        }
        assert_eq!(of_in("¿Quién la conoció?", Some(Lang::Ca)), Lang::Es);
    }

    #[test]
    fn a_colour_note_in_each_language() {
        let parts = vec!["La Terreur".to_string(), "Bastille".to_string()];
        assert_eq!(coloured_note(Lang::Fr, "red", &parts), "Mis en rouge : La Terreur, Bastille.");
        assert_eq!(coloured_note(Lang::Es, "blue", &parts[..1]), "Puesto en azul: La Terreur.");
        assert_eq!(coloured_note(Lang::De, "green", &parts[..1]), "Grün markiert: La Terreur.");
    }

    #[test]
    fn a_catalan_aside_without_accents_is_catalan() {
        assert_eq!(of_in("una pregunta q no te res a veure, quants anys te la terra", None), Lang::Ca);
        assert_eq!(of_in("ok tornem-hi. fes-me un quadre comparant respiracio i fermentacio", None), Lang::Ca);
        assert_eq!(of_in("tengo una pregunta, cuantos años tiene la tierra", None), Lang::Es, "Spanish stays Spanish");
        assert_eq!(of_in("hazme un resumen de la historia de los Paises Bajos", None), Lang::Es);
    }

    #[test]
    fn dutch_is_heard_and_answered_in_dutch() {
        assert_eq!(of("kun je een brief schrijven naar mijn buren over de lift"), Lang::Nl);
        assert_eq!(of("maak 6 dia's over de Gouden Eeuw voor mijn spreekbeurt morgen"), Lang::Nl);
        assert_eq!(of("hazme un resumen de la historia de los Paises Bajos"), Lang::Es, "Spanish about the Netherlands stays Spanish");
        assert!(offline_deck_note(Lang::Nl).contains("Offline gemaakt"));
        assert_eq!(wiki_code(Lang::Nl), "nl");
    }

    #[test]
    fn short_french_and_italian_deck_asks_are_not_spanish() {
        // Made-up asks of the same shape as the online deck misses.
        assert_eq!(of("j'ai un oral sur les abeilles lundi, tu peux me faire un truc à montrer ?"), Lang::Fr);
        assert_eq!(of("mi fai una presentazione su Matera per la classe?"), Lang::It);
        assert_eq!(of("hazme una presentacion sobre las abejas para el lunes"), Lang::Es, "Spanish stays Spanish");
        assert_eq!(of("dime una cosa de la clase de historia"), Lang::Es, "Spanish 'di' words stay Spanish");
    }

    #[test]
    fn short_french_and_catalan_asks_are_heard() {
        // Made-up asks of the same shape as the robot's misses (11-12).
        assert_eq!(of("tableau chronologique de la guerre froide stp"), Lang::Fr);
        assert_eq!(of("change la fin a 1990 et ajoute la chute du mur"), Lang::Fr);
        assert_eq!(of("cambia el final a 1990 y añade la caída del muro"), Lang::Es);
        assert_eq!(of("fes un esquema de la segona revolucio industrial"), Lang::Ca);
        assert_eq!(of("qui va guanyar el nobel de literatura 2025"), Lang::Ca);
        assert_eq!(of("quan van declarar els castells patrimoni"), Lang::Ca);
        assert_eq!(of("i quin dia de la setmana cau"), Lang::Ca);
        assert_eq!(of("explica'm el cicle de l'aigua en 3 linies"), Lang::Ca);
        assert_eq!(of("quin idioma es parla a andorra"), Lang::Ca);
        assert_eq!(of("cuantos dias faltan para el 3 de mayo"), Lang::Es, "Spanish stays Spanish");
        assert_ne!(of("el real madrid va ganar ayer"), Lang::Ca, "lazy Spanish va + infinitive: one mark only");
        assert_eq!(of("mañana va hacer frio en madrid"), Lang::Es, "lazy Spanish 'va hacer'");
        assert_eq!(of("explain this technique please"), Lang::En);
        assert_eq!(of("hazme una línea del tiempo de la historia de roma"), Lang::Es);
    }

    #[test]
    fn a_short_message_takes_the_chats_language() {
        assert_eq!(of_chat("supprime l'avant-derniere", "Le système immunitaire est notre défense contre les microbes."), Lang::Fr);
        assert_eq!(of_chat("remove the last one", "Le système immunitaire est notre défense contre les microbes."), Lang::En);
        assert_eq!(of_chat("quita la ultima", "The water cycle"), Lang::Es);
    }

    #[test]
    fn the_language_of_a_message() {
        assert_eq!(of("fais-moi une présentation de 6 diapos sur la photosynthèse"), Lang::Fr);
        assert_eq!(of("necessito unes diapositives sobre la Renaixença catalana, vuit com a molt"), Lang::Ca);
        assert_eq!(of("quantes diapos te ara?"), Lang::Ca);
        assert_eq!(of("coloca mais dois falando da Tarsila e do Oswald"), Lang::Pt);
        assert_eq!(of("The Dust Bowl was a period of severe dust storms. Many families had to leave, and some would die on the road."), Lang::En);
        assert_eq!(of("Die Kinder spielen im Garten und das ist schön"), Lang::De);
        assert_eq!(of_chat("retira a ironia", "faz-me cartões de estudo sobre as figuras de estilo"), Lang::Pt);
        assert_eq!(of("faz uma apresentação de 5 slides sobre o ciclo da água"), Lang::Pt);
        assert_eq!(of("faz slides sobre a revolucao industrial"), Lang::Pt, "typed without accents");
        assert_eq!(of("make me a deck about cacao farming"), Lang::En);
        assert_eq!(of("fes-me una presentació de 5 diapos sobre el canvi climàtic"), Lang::Ca);
        assert_eq!(of("escriu-me una carta de motivació per fer pràctiques en un hotel"), Lang::Ca);
        assert_eq!(of("hazme una presentación de 5 diapositivas sobre la revolución francesa"), Lang::Es);
        assert_eq!(of("quanto está o euro em relação ao dólar hoje?"), Lang::Pt);
        assert_eq!(of("quel temps fait-il à Paris aujourd'hui ?"), Lang::Fr);
        assert_eq!(of("qui va guanyar la lliga l'any passat? vull saber-ho avui"), Lang::Ca);
        assert_eq!(of("fes-me una presentació sobre els volcans, gràcies"), Lang::Ca);
        assert_eq!(of("hazme una presentación sobre los volcanes de Canarias"), Lang::Es);
        assert_eq!(of("make me a deck about volcanoes"), Lang::En);
        assert_eq!(of("chi ha vinto lo scudetto quest'anno? grazie"), Lang::It);
        assert_eq!(of("wer hat heute das Spiel gewonnen? danke"), Lang::De);
        assert_eq!(of("cuál es la capital de Italia"), Lang::Es);
    }

    // Devil set and agent set, 22 Nov: slang Spanish read as English, Catalan as French or
    // Portuguese; a message with no language of its own follows the app's.
    #[test]
    fn short_and_slangy_messages_keep_their_language() {
        assert_eq!(of_in("pon algo tranqui en spotify pa estudiar", None), Lang::Es);
        assert_eq!(of_in("respon a l'Ana que dijous em va bé", None), Lang::Ca);
        assert_eq!(of_in("deixa de cobrar-me Amazon Prime", None), Lang::Ca);
        assert_eq!(of_in("spotify lofi", Some(Lang::Es)), Lang::Es);
        assert_eq!(of_in("spotify lofi", None), Lang::En);
        assert_eq!(of_in("play lofi on spotify", Some(Lang::Es)), Lang::En);
        assert_eq!(of_in("tidy my downloads", Some(Lang::Ca)), Lang::En);
        assert_eq!(of_in("my todo list app is slow", None), Lang::En);
        assert_eq!(of_in("cuantas imagenes puedo hacer al dia", None), Lang::Es);
    }
}

/// Spanish or Catalan by words only that language uses, for the short asks the app answers itself
/// ("sigo pagando disney? q ni lo uso", "Quant pago de Netflix, amb IVA i sense?" got English, fresh
/// set b, m34, 23 Nov). None when neither shows.
pub fn es_or_ca_by_words(message: &str) -> Option<Lang> {
    let lower = crate::text_safe::lower(message);
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '·').filter(|w| !w.is_empty()).collect();
    const CA: &[&str] = &[
        "amb", "sense", "tinc", "quant", "quants", "quanta", "quantes", "aquesta", "aquest", "aquests", "què", "perquè", "també", "vull", "puc", "fer", "meu", "meva", "meus",
        "dels", "als", "pel", "pels", "doncs", "gaire", "avui", "demà", "dimecres", "dijous", "divendres", "dissabte", "diumenge", "dilluns", "dimarts", "sóc", "estic", "ets",
        "teu", "teva", "nosaltres", "vosaltres", "seva", "quin", "quina", "quines", "quins", "res", "algú", "mai", "encara", "ja", "són", "l'", "d'", "m'", "t'", "s'",
        // "envia un whats al 624664115: arribo a les 8" got English.
        "arribo", "arribaré", "dient", "digues", "envia'm", "escriu", "vinc", "vaig",
        // "q havia de comprar?" was answered in Portuguese.
        "havia", "havies", "havíem", "hauria", "hauries", "haig", "puguis", "vulguis", "llista", "comprar-ho",
        // "Ajuda'm a contestar a la mare" was answered in Portuguese about tides.
        "ajuda'm", "ajudam", "digues-li", "meua", "meues", "comence", "quan", "endreça'm", "fes-me", "posa'm",
        // "fes un mapa conceptual de les capes de la terra": Spanish never writes "fes".
        "fes",
    ];
    const ES: &[&str] = &[
        "sigo", "pagando", "tengo", "quiero", "puedo", "también", "porque", "gracias", "dónde", "cuándo", "cuánto", "cuanto", "cuanta", "ahora", "hoy", "mañana", "manana",
        "ni", "q", "estoy", "eres", "tienes", "puedes", "pero", "muy", "nada", "algo", "alguien", "nunca", "todavía", "todavia", "mío", "mía", "cobran", "cobra",
        "pago", "pagar", "miércoles", "jueves", "viernes", "sábado", "domingo", "lunes", "martes", "quitarme", "ábreme", "abreme", "dime", "dame", "hazme", "oye",
    ];
    let ca = words.iter().filter(|w| CA.contains(w) || w.starts_with("l'") || w.starts_with("d'") || w.starts_with("m'")).count();
    let es = words.iter().filter(|w| ES.contains(w)).count();
    match (ca, es) {
        (0, 0) => None,
        (c, e) if c > e => Some(Lang::Ca),
        (c, e) if e > c => Some(Lang::Es),
        _ => None,
    }
}

/// `es_or_ca_by_words` where a wrong guess costs a whole answer: only words no other language writes count, the short
/// forms before an apostrophe ("l'", "d'": French and Italian too) do not.
pub fn es_or_ca_surely(message: &str) -> Option<Lang> {
    // Also German, Dutch, French, Italian, Portuguese, English or a name.
    const SHARED: &[&str] = &[
        "als", "ja", "dels", "pels", "pel", "dient", "ets", "mai", "res", "fer", "fes", "sense", "quant", "quants", "quanta", "quantes", "quan", "quin", "seva", "teva",
        "meu", "teu", "meus", "havia", "pero", "ni", "q", "nada", "algo", "nunca", "porque", "pagar", "pago", "pagando", "cobra", "dime", "dame", "domingo", "martes", "lunes", "sigo", "tengo",
    ];
    let lower = crate::text_safe::lower(message);
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '·')
        .map(|w| w.split_once('\'').filter(|(short, _)| short.chars().count() == 1).map_or(w, |(_, rest)| rest))
        .filter(|w| !w.is_empty() && !SHARED.contains(w))
        .collect();
    es_or_ca_by_words(&words.join(" "))
}

/// English with a foreign word or a name in it ("what does mañana mean"): two everyday English words or more.
pub fn plainly_english(message: &str) -> bool {
    // Those a Catalan or Spanish message has too ("any" is a year).
    const BORROWED: &[&str] = &["any", "all", "ok", "email", "emails", "play", "stop", "song", "music"];
    let lower = crate::text_safe::lower(message);
    lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|w| (MARKS[0].1.contains(w) || ENGLISH_EVERYDAY.contains(w)) && !BORROWED.contains(w))
        .count()
        >= 2
}

#[cfg(test)]
mod catalan_more_tests {
    use super::*;
    #[test]
    fn a_word_other_languages_write_too_is_no_sign() {
        for other in [
            "Ist Holz leichter als Wasser?", "ja, bitte noch einmal kürzer", "is een tomaat groter dan als je hem kookt", "il ne reste plus d'eau, quant au pain",
            "non ho mai visto la neve", "porque o mar nunca fica quieto", "does it make sense to go to Fes in May",
        ] {
            assert_eq!(es_or_ca_surely(other), None, "{other}");
        }
        assert!(plainly_english("what does mañana mean"));
        assert!(!plainly_english("quin any van fer el email, ho saps?"));
        assert_eq!(es_or_ca_surely("quines plantes aguanten el sol"), Some(Lang::Ca));
        assert_eq!(es_or_ca_surely("quiero saber por qué flota un barco"), Some(Lang::Es));
    }

    #[test]
    fn catalan_with_no_accent_marks_is_catalan() {
        assert_eq!(of_in("quant em costaria anar-me'n del pis al març?", None), Lang::Ca);
    }
}
