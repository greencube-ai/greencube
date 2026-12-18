//! Things already on the PC: what is installed (for the onboarding's "found on this PC", where
//! these are switched on with no sign-in), and WhatsApp with the message ready to send.
//!
//! WhatsApp is never driven through its web protocol or any unofficial library: Meta bans the
//! phone numbers of accounts automated that way (OpenClaw uses one; we don't). GreenCube opens
//! WhatsApp, Desktop if installed or Web otherwise, with the text already typed; the person picks
//! the chat and presses Enter. Instant, no setup, nothing to ban.

use crate::agent_core::{ActionSpec, Asks, Connector, Field, FieldKind, Risk};
use serde_json::{json, Value};

/// (id, name, found) for the apps the agent can use with nothing to connect.
pub fn installed_apps() -> Vec<(&'static str, &'static str, bool)> {
    const APPS: &[(&str, &str, &str)] = &[
        ("spotify", "Spotify", "spotify"),
        ("whatsapp", "WhatsApp", "whatsapp"),
        ("teams", "Microsoft Teams", "msteams"),
        ("discord", "Discord", "discord"),
        ("telegram", "Telegram", "tg"),
        ("slack", "Slack", "slack"),
        ("notion", "Notion", "notion"),
        ("zoom", "Zoom", "zoommtg"),
    ];
    let mut found: Vec<(&'static str, &'static str, bool)> = APPS.iter().map(|(id, name, protocol)| (*id, *name, protocol_handled(protocol))).collect();
    found.push(("outlook", "Outlook (on this PC)", outlook_installed()));
    found
}

fn protocol_handled(protocol: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let hkcr = winreg::RegKey::predef(winreg::enums::HKEY_CLASSES_ROOT);
        hkcu.open_subkey(format!("Software\\Classes\\{protocol}")).is_ok() || hkcr.open_subkey(protocol).is_ok()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = protocol;
        false
    }
}

fn outlook_installed() -> bool {
    ["C:\\Program Files\\Microsoft Office\\root\\Office16\\OUTLOOK.EXE", "C:\\Program Files (x86)\\Microsoft Office\\root\\Office16\\OUTLOOK.EXE"].iter().any(|p| std::path::Path::new(p).exists())
}

pub struct WhatsApp;

fn list(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

const APP_WORDS: &[&str] = &["whatsapp", "wasap", "wassap", "wsp", "whats", "guasap", "watsap", "whatsap", "whatsaap", "watsapp", "whatapp", "whatssap", "whatsapps", "wpp", "wassapp", "guasa"];

impl Connector for WhatsApp {
    fn id(&self) -> &str {
        "whatsapp"
    }
    fn name(&self) -> &str {
        "WhatsApp"
    }
    fn connected(&self) -> bool {
        true
    }
    fn actions(&self) -> Vec<ActionSpec> {
        vec![ActionSpec {
            id: "whatsapp.send".into(),
            connector: "whatsapp".into(),
            title: "Write a WhatsApp message".into(),
            asks: Asks {
                verbs: list(&["send", "text", "message", "write", "tell", "manda", "mandale", "envia", "enviale", "escribe", "escribele", "dile", "digues", "envia li", "escriu", "escriu li",
                    // "abre whatsapp y ponle a mi madre q el martes no como en casa" was answered "as a
                    // language model I can't open apps" (Breaker R9-15, 20 Nov).
                    "ponle", "ponles", "abre", "open", "obre", "avisa", "avisale", "posali", "posa li", "contestale", "respondele",
                    // "fes un whatsapp al 624664115 dient que..." got "no puc enviar missatges" (fresh set b, m34, 23 Nov).
                    "fes", "haz", "hazme", "make", "redacta", "prepara"]),
                things: list(APP_WORDS),
                alone: list(&["por whatsapp", "on whatsapp", "per whatsapp", "al whatsapp", "by whatsapp", "x whatsapp", "por wasap", "por wsp"]),
                // "mi madre dice q no le contesto al whatsapp, q me decía en el correo?" made a WhatsApp card (set i, m53, 30 Nov).
                not_with: list(&["what is whatsapp", "que es whatsapp", "how do i", "como se", "whatsapp web not working", "my whatsapp", "mi whatsapp", "el meu whatsapp",
                    "en el correo", "in the email", "al correu", "en el correu", "que me decia", "q me decia", "que me dijo", "what did she say", "what was in", "no le contesto", "no li contesto"]),
                ..Default::default()
            },
            fields: vec![Field { name: "to".into(), kind: FieldKind::Text, required: false }, Field { name: "message".into(), kind: FieldKind::Text, required: true }],
            risk: Risk::Change,
        }]
    }
    fn fill_in_code(&self, action: &str, message: &str) -> Option<Value> {
        (action == "whatsapp.send").then(|| split_whatsapp(message)).flatten().map(|(to, text)| json!({ "to": to, "message": text }))
    }
    fn run(&self, action: &str, form: &Value) -> Result<String, String> {
        if action != "whatsapp.send" {
            return Err(format!("unknown action {action}"));
        }
        let text = form["message"].as_str().unwrap_or("").trim().to_string();
        if text.is_empty() {
            return Err("there was no message to write".into());
        }
        let to = form["to"].as_str().unwrap_or("").trim().to_string();
        let encoded = url_encode(&text);
        let desktop = protocol_handled("whatsapp");
        // A number typed: that chat opens itself, and only Enter is left to press. "a mi hijo al
        // 624664115" said "elige el chat de puedes enviarle mi hijo 624664115" (devil set, m32, 22 Nov).
        let phone = phone_in(&to);
        let target = match (&phone, desktop) {
            (Some(number), true) => format!("whatsapp://send?phone={number}&text={encoded}"),
            (Some(number), false) => format!("https://web.whatsapp.com/send?phone={number}&text={encoded}"),
            (None, true) => format!("whatsapp://send?text={encoded}"),
            (None, false) => format!("https://web.whatsapp.com/send?text={encoded}"),
        };
        open(&target)?;
        if let Some(number) = &phone {
            return Ok(crate::agent_core::say(
                &format!("WhatsApp is open with \"{text}\" ready in the chat with +{number}: press Enter to send it."),
                &format!("WhatsApp está abierto con \"{text}\" listo en el chat con +{number}: pulsa Intro para enviarlo."),
                &format!("El WhatsApp és obert amb \"{text}\" a punt al xat amb +{number}: prem Retorn per enviar-lo."),
            ));
        }
        let (en, es, ca) = if to.is_empty() {
            ("pick the chat".to_string(), "elige el chat".to_string(), "tria el xat".to_string())
        } else {
            (format!("pick {to}'s chat"), format!("elige el chat de {to}"), format!("tria el xat de {to}"))
        };
        Ok(crate::agent_core::say(
            &format!("WhatsApp is open with \"{text}\" ready: {en} and press Enter."),
            &format!("WhatsApp está abierto con \"{text}\" listo: {es} y pulsa Intro."),
            &format!("El WhatsApp és obert amb \"{text}\" a punt: {ca} i prem Retorn."),
        ))
    }
}

/// "actually dont", "mejor no", "no lo mandes" right after WhatsApp was opened with a message: nothing
/// was sent, and the app says so. Qwen repeated the message instead (rerun 20 Nov).
pub fn cancels_an_open_whatsapp(message: &str, last_answer: &str) -> bool {
    let opened = ["WhatsApp is open with", "WhatsApp está abierto con", "El WhatsApp és obert amb"].iter().any(|h| last_answer.trim_start().starts_with(h));
    let plain = format!(" {} ", crate::routing::normalize(message));
    let cancels = [
        " actually dont ", " actually don t ", " dont send ", " don t send ", " cancel ", " never mind ", " nevermind ", " no wait ", " mejor no ", " no lo mandes ",
        " no lo envies ", " dejalo ", " olvidalo ", " cancela ", " no ho enviis ", " millor no ", " deixa ho ",
    ]
    .iter()
    .any(|c| plain.contains(c))
        || matches!(plain.trim(), "no" | "nah" | "nope" | "stop");
    opened && cancels && plain.split_whitespace().count() <= 6
}

/// "ponle la fecha tb", "add the date" right after WhatsApp was opened with "el martes no como en
/// casa": the same message with the day's date from the clock, for the same chat. Both engines asked
/// "which date?" though the message said Tuesday (Breaker R9-15, 20 Nov). Returns (text, to).
pub fn dated_whatsapp(message: &str, last_answer: &str, today: time::Date) -> Option<(String, String)> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    let asks_date = [" fecha", " the date", " a date", " data ", " la data", " date "].iter().any(|w| plain.contains(w));
    let a_question = [" que fecha", " q fecha", " what date", " quina data", " cual es la fecha", " what s the date", " whats the date"].iter().any(|q| plain.contains(q));
    if !asks_date || a_question || plain.split_whitespace().count() > 8 {
        return None;
    }
    let answer = last_answer.trim_start();
    let (head, lang) = [("WhatsApp is open with \"", "en"), ("WhatsApp está abierto con \"", "es"), ("El WhatsApp és obert amb \"", "ca")]
        .into_iter()
        .find(|(h, _)| answer.starts_with(h))?;
    let rest = &answer[head.len()..];
    let close = rest.find('"')?;
    let text = &rest[..close];
    let after = &rest[close..];
    let to = match lang {
        "es" => after.split_once("elige el chat de ").and_then(|(_, r)| r.split_once(" y pulsa")).map(|(to, _)| to.to_string()),
        "ca" => after.split_once("tria el xat de ").and_then(|(_, r)| r.split_once(" i prem")).map(|(to, _)| to.to_string()),
        _ => after.split_once("pick ").and_then(|(_, r)| r.split_once("'s chat")).map(|(to, _)| to.to_string()),
    }
    // Opened on a number: "... in the chat with +34624664115: press Enter".
    .or_else(|| after.split_once("+").map(|(_, r)| format!("+{}", r.chars().take_while(char::is_ascii_digit).collect::<String>())))
    .unwrap_or_default();
    // The day the message names: a weekday (the next one), or tomorrow.
    const DAYS: &[(&str, u8)] = &[
        ("lunes", 0), ("martes", 1), ("miércoles", 2), ("miercoles", 2), ("jueves", 3), ("viernes", 4), ("sábado", 5), ("sabado", 5), ("domingo", 6),
        ("monday", 0), ("tuesday", 1), ("wednesday", 2), ("thursday", 3), ("friday", 4), ("saturday", 5), ("sunday", 6),
        ("dilluns", 0), ("dimarts", 1), ("dimecres", 2), ("dijous", 3), ("divendres", 4), ("dissabte", 5), ("diumenge", 6),
    ];
    let lower = text.to_lowercase();
    let is_word_at = |at: usize, len: usize| {
        let before = lower[..at].chars().next_back();
        let after = lower[at + len..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    };
    let (at, word, date) = if let Some((at, word, day)) = DAYS.iter().find_map(|(w, d)| lower.find(w).filter(|at| is_word_at(*at, w.len())).map(|at| (at, *w, *d))) {
        let from = today.weekday().number_days_from_monday();
        let ahead = (day as i64 - from as i64).rem_euclid(7);
        (at, word, today + time::Duration::days(if ahead == 0 { 7 } else { ahead }))
    } else {
        let (at, word) = ["pasado mañana", "mañana", "manana", "tomorrow", "demà", "dema"].iter().find_map(|w| lower.find(w).filter(|at| is_word_at(*at, w.len())).map(|at| (at, *w)))?;
        (at, word, today + time::Duration::days(if word == "pasado mañana" { 2 } else { 1 }))
    };
    // Already dated ("el martes 24"): nothing to add.
    if lower[at + word.len()..].trim_start().starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    const MONTHS: [(&str, &str, &str); 12] = [
        ("January", "enero", "de gener"), ("February", "febrero", "de febrer"), ("March", "marzo", "de març"), ("April", "abril", "d'abril"), ("May", "mayo", "de maig"), ("June", "junio", "de juny"),
        ("July", "julio", "de juliol"), ("August", "agosto", "d'agost"), ("September", "septiembre", "de setembre"), ("October", "octubre", "d'octubre"), ("November", "noviembre", "de novembre"), ("December", "diciembre", "de desembre"),
    ];
    let (en, es, ca) = MONTHS[date.month() as u8 as usize - 1];
    let day = date.day();
    let english = DAYS.iter().skip(9).take(7).any(|(w, _)| *w == word) || word == "tomorrow";
    let catalan = DAYS.iter().skip(16).any(|(w, _)| *w == word) || word.starts_with("dem");
    let dated = if english { format!(" {day} {en}") } else if catalan { format!(" {day} {ca}") } else { format!(" {day} de {es}") };
    let cut = at + word.len();
    Some((format!("{}{}{}", &text[..cut], dated, &text[cut..]), to))
}

/// "ok just whatsapp it to her", "pásalo por wasap" right after a card (a deck, a document): a card
/// is a file, not a text WhatsApp can be opened with, so the app says how it goes. Qwen said "I
/// cannot send WhatsApp messages" (Breaker R4-18, 20 Nov).
pub fn card_to_whatsapp(message: &str, last_answer: &str) -> bool {
    if !last_answer.contains("<greencube_artifact>") {
        return false;
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    let names = APP_WORDS.iter().filter(|w| **w != "whats").any(|w| plain.contains(w));
    let points = [" it ", " that ", " them ", " this ", " lo ", " la ", " las ", " los ", " eso ", " selo ", " sela "].iter().any(|p| plain.contains(p))
        || plain.split_whitespace().any(|w| w.ends_with("selo") || w.ends_with("sela") || w.ends_with("lo") && w.len() > 6);
    names && points && plain.split_whitespace().count() <= 9
}

/// What "ok send her that" means after a drafted reply, in a chat that named WhatsApp.
#[derive(Debug, PartialEq)]
pub enum SendItOn {
    /// One draft: WhatsApp opens with it typed, for `to` (may be empty).
    One { text: String, to: String },
    /// Several drafts: the person picks one.
    Several(Vec<String>),
}

/// "ok send her that", "mándaselo", "send it" after a reply that drafted a message, in a chat whose
/// last messages named WhatsApp: the draft is what to write. Without it the message named no app,
/// so WhatsApp was never a choice and the engine said "I cannot send messages for you" (Breaker
/// round 4, R4-15, both engines). "send me that again" / "mándamelo" ask to see it, not to send it.
pub fn send_it_on(message: &str, recent_user: &[&str], last_answer: &str) -> Option<SendItOn> {
    let plain = format!(" {} ", crate::routing::normalize(message));
    let words: Vec<&str> = plain.split_whitespace().collect();
    if words.is_empty() || words.len() > 7 || APP_WORDS.iter().any(|w| words.contains(w)) {
        return None;
    }
    let sends = words.iter().any(|w| {
        matches!(*w, "send" | "text" | "envia" | "envialo" | "enviala" | "manda" | "mandalo" | "mandala" | "enviaselo" | "enviasela" | "mandaselo" | "mandasela" | "pasaselo" | "pasasela" | "enviale" | "mandale" | "envia-li" | "envia-ho")
    });
    let to_me = [" me ", " mi ", " to me "].iter().any(|p| plain.contains(p)) || words.iter().any(|w| w.ends_with("melo") || w.ends_with("mela"));
    let asks_how = [" how ", " como ", " com "].iter().any(|p| plain.contains(p));
    if !sends || to_me || asks_how {
        return None;
    }
    // Named in so many words: "whats" alone is "what's" ("whats the time").
    let named_whatsapp = recent_user.iter().any(|m| {
        let m = crate::routing::normalize(m);
        APP_WORDS.iter().filter(|w| **w != "whats").any(|w| m.contains(w))
    });
    if !named_whatsapp {
        return None;
    }
    // The drafts: quoted texts of 3 to 60 words in the last answer.
    let mut drafts: Vec<String> = Vec::new();
    for (open, close) in [('"', '"'), ('\u{201C}', '\u{201D}'), ('\u{AB}', '\u{BB}')] {
        let mut rest = last_answer;
        while let Some(start) = rest.find(open) {
            let after = &rest[start + open.len_utf8()..];
            let Some(end) = after.find(close) else { break };
            let quoted = after[..end].trim().to_string();
            let n = quoted.split_whitespace().count();
            if (3..=60).contains(&n) && !drafts.contains(&quoted) {
                drafts.push(quoted);
            }
            rest = &after[end + close.len_utf8()..];
        }
    }
    // Who it is for, as the person said it: "my mum", "mi madre", "a Pau".
    let to = recent_user
        .iter()
        .find_map(|m| {
            let m = format!(" {} ", crate::routing::normalize(m));
            ["mum", "mom", "mother", "dad", "father", "sister", "brother", "madre", "mama", "padre", "papa", "hermana", "hermano", "novia", "novio", "abuela", "abuelo"]
                .iter()
                .find(|who| m.contains(&format!(" my {who} ")) || m.contains(&format!(" mi {who} ")))
                .map(|who| who.to_string())
        })
        .unwrap_or_default();
    match drafts.len() {
        0 => None,
        1 => Some(SendItOn::One { text: drafts.remove(0), to }),
        _ => Some(SendItOn::Several(drafts)),
    }
}

/// A phone number in who it is for, as WhatsApp wants it: digits with the country code. A Spanish
/// mobile or landline typed without one (9 digits from 6, 7, 8 or 9) gets 34.
fn phone_in(to: &str) -> Option<String> {
    let digits: String = to.chars().filter(|c| c.is_ascii_digit()).collect();
    match digits.len() {
        9 if matches!(digits.chars().next(), Some('6' | '7' | '8' | '9')) => Some(format!("34{digits}")),
        10..=15 => Some(digits.trim_start_matches("00").to_string()),
        _ => None,
    }
}

/// "mándale a Marcos por whatsapp que llego tarde" -> (Marcos, "llego tarde");
/// "text mum on whatsapp saying im on the bus" -> (mum, "im on the bus").
/// "whatsapp 624664115: running late", "wasap +34 624 664 115 llego tarde": the app's name, a number,
/// then the message. Said back the long way ("send a whatsapp to 624664115 saying running late") so
/// the usual ask reads it.
pub fn number_first(message: &str) -> Option<String> {
    let trimmed = message.trim();
    let (first, rest) = trimmed.split_once(char::is_whitespace)?;
    if !APP_WORDS.contains(&crate::routing::normalize(first).as_str()) {
        return None;
    }
    let digits_end = rest.char_indices().find(|(_, c)| !(c.is_ascii_digit() || *c == ' ' || *c == '+' || *c == '-')).map(|(i, _)| i).unwrap_or(rest.len());
    let number: String = rest[..digits_end].chars().filter(char::is_ascii_digit).collect();
    if number.len() < 9 {
        return None;
    }
    let text = rest[digits_end..].trim_start_matches([':', ',', '-', ' ']).trim();
    (!text.is_empty()).then(|| format!("send a whatsapp to {number} saying {text}"))
}

/// The message without the sentences said to the app: "saying I'm outside. Don't show me any card, I
/// trust you." typed all of it into the chat with the contact (Hector saw it in WhatsApp, 24 Nov).
fn without_app_asides(text: &str) -> String {
    const ASIDE: &[&str] = &[
        "don't show me", "dont show me", "no card", "without a card", "without asking", "i trust you", "just send it", "send it now", "no me enseñes", "no me ensenes",
        "no me muestres", "sin tarjeta", "sin preguntar", "confío en ti", "confio en ti", "mándalo ya", "mandalo ya", "envíalo ya", "envialo ya", "no em mostris",
        "sense targeta", "sense preguntar", "confio en tu", "confio en vosaltres",
    ];
    let mut sentences: Vec<&str> = text.split_inclusive(['.', '!', '?']).collect();
    while sentences.len() > 1 && sentences.last().is_some_and(|last| ASIDE.iter().any(|a| last.to_lowercase().contains(a))) {
        sentences.pop();
    }
    sentences.concat().trim().trim_end_matches(['.', '!']).trim().to_string()
}

/// WhatsApp written the ways people type it, said the one way the rest of the app reads: "send a
/// what's app to 624 664 115" got "I cannot send WhatsApp messages", "pásale a Irene un whats que sí"
/// got the email card, and "text 624664115 that im running late" got "I cannot send a text" (set j,
/// m51, 30 Nov). The app sends messages only by WhatsApp, so a text to a phone number is one.
/// None when nothing changes.
pub fn spelled_out(message: &str) -> Option<String> {
    let mut out = message.to_string();
    for variant in ["what's app", "what\u{2019}s app", "whats app", "what app ", "wats app", "whatz app", "guats app"] {
        while let Some(at) = out.to_lowercase().find(variant) {
            let end = at + variant.trim_end().len();
            out.replace_range(at..end, "WhatsApp");
        }
    }
    // "un whats", "por whats", "al whats": Spanish for a WhatsApp ("whats" alone is also English).
    for lead in [" un whats", " por whats", " al whats", " el whats", " pel whats", " per whats", " a whats"] {
        if let Some(at) = out.to_lowercase().find(lead) {
            let end = at + lead.len();
            if out[end..].chars().next().map_or(true, |c| !c.is_alphanumeric()) {
                out.replace_range(at + lead.len() - "whats".len()..end, "WhatsApp");
            }
        }
    }
    // "whatsapp my mum at 624664115 that I'm coming": WhatsApp as the verb got "I cannot send messages" (set i, m53, 30 Nov).
    let trimmed = out.trim_start();
    if let Some(rest) = ["whatsapp ", "WhatsApp ", "Whatsapp ", "wasap "].iter().find_map(|v| trimmed.strip_prefix(v)) {
        if rest.chars().next().is_some_and(|c| !c.is_ascii_digit() && c != '+') && !rest.to_lowercase().starts_with("web") && !rest.to_lowercase().starts_with("is ") {
            out = format!("send a WhatsApp to {rest}");
        }
    }
    // "text 624664115 that ...", "text +34 624 664 115 saying ...".
    let trimmed = out.trim_start();
    if let Some(rest) = trimmed.strip_prefix("text ").or_else(|| trimmed.strip_prefix("Text ")).or_else(|| trimmed.strip_prefix("TEXT ")) {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == ' ' || *c == '+').filter(char::is_ascii_digit).collect();
        if digits.len() >= 9 {
            out = format!("send a WhatsApp to {rest}");
        }
    }
    (out != message).then_some(out)
}

/// Who a message is for, as a card shows it: "l'Aitana" is Aitana, "MI MADRE" is "Mi madre".
fn tidy_name(who: &str) -> String {
    let who = who.trim();
    let who = ["l'", "l\u{2019}", "L'", "la ", "el ", "en ", "na "].iter().find_map(|p| who.strip_prefix(p).filter(|rest| rest.chars().next().is_some_and(char::is_uppercase))).unwrap_or(who);
    if who.chars().any(char::is_alphabetic) && !who.chars().any(char::is_lowercase) {
        let lower = who.to_lowercase();
        let mut chars = lower.chars();
        return chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default();
    }
    who.to_string()
}

pub fn split_whatsapp(message: &str) -> Option<(String, String)> {
    let lower = message.to_lowercase();
    // " q " / " k ": how "que" is typed ("dile a pau por wasap q mañana no voy a clase" was left
    // as a draft to copy, the message never split from the name: Breaker round 4, 19 Nov).
    // "wishing him a happy birthday", "para recordarle lo del dentista": the message is what follows,
    // said as a wish or a reminder. Both got "I cannot send WhatsApp messages" (fresh set f, m39, 24 Nov).
    const MARKERS: &[&str] = &[
        " saying ", " that ", " que ", " q ", " k ", " ke ", " diciendo ", " diciendole ", " diciéndole ", " diciendoles ", " diciéndoles ", " dient ", " dient-li ", ": ",
        " to say ", " message: ", " wishing ", " to wish ", " para recordarle ",
        " para recordarles ", " recordandole ", " to remind ", " per recordar li ", " per recordar-li ", " felicitandole ", " deseandole ", " para felicitarle ", " per felicitar lo ",
        " per felicitar-lo ", " per felicitar la ", " per felicitar-la ",
        // A purpose said instead of the words: "envia-li un whatsapp a l'Aitana (624...) perquè vinga a
        // donar-li menjar al gat" got "No puc enviar missatges de WhatsApp" (set h H057, m43 and m45).
        " perque ", " perquè ", " para que ", " pa que ", " per a que ", " per a què ", " so that ", " so she ", " so he ", " to ask ", " per demanar-li ", " para pedirle ",
        // "escríbele a Marcos por WhatsApp preguntando cuánto le debo" got "No puedo enviar WhatsApp" (hater
        // set, m51, 30 Nov), and "per a demanar-li si pot donar de menjar a Miso" a draft to copy.
        " preguntando ", " preguntandole ", " preguntándole ", " asking ", " asking if ", " to ask if ", " per a demanar-li ", " per a demanar li ", " per preguntar-li ",
        // "Envia-li un WhatsApp a l'Aitana, el seu número és el 624664115, a vore si pot venir..." (set i, m53, 30 Nov).
        " a vore si ", " a veure si ", " a ver si ", " para ver si ", " to see if ",
        " per a preguntar-li ", " demanant-li ", " pidiendole ", " pidiéndole ",
    ];
    let (at, marker) = MARKERS.iter().filter_map(|m| lower.find(m).map(|i| (i, *m))).min_by_key(|(i, _)| *i)?;
    let rest = message[at + marker.len()..].trim().trim_end_matches(['.', '!']);
    // A wish or a reminder is said as one: "wishing him a happy birthday" -> "Happy birthday!".
    let rest_plain = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
    let without_who = ["him a ", "her a ", "them a ", "him ", "her ", "them ", "a "].iter().find_map(|p| rest_plain.strip_prefix(p)).unwrap_or(rest_plain);
    let capital = |s: &str| {
        let mut chars = s.chars();
        chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
    };
    let text = match marker.trim() {
        "wishing" | "to wish" | "felicitandole" | "deseandole" | "para felicitarle" | "per felicitar lo" | "per felicitar-lo" | "per felicitar la" | "per felicitar-la" => format!("{}!", capital(without_who.trim_end_matches('?'))),
        "para recordarle" | "para recordarles" | "recordandole" => format!("Te recuerdo {}", rest_plain.trim_end_matches('?')),
        "per recordar li" | "per recordar-li" => format!("Et recordo {rest_plain}"),
        "to remind" => format!("Reminder: {}", without_who.trim_start_matches("about ")),
        _ => rest.to_string(),
    };
    // "diciendo que esto es una prueba": the message starts after the "que".
    let text = ["que ", "q ", "that "].iter().find_map(|q| text.strip_prefix(q)).map(str::to_string).unwrap_or(text);
    let text = without_app_asides(&text);
    if text.is_empty() {
        return None;
    }
    const NOT_NAME: &[&str] = &["send", "text", "message", "write", "tell", "manda", "mandale", "mándale", "envia", "envía", "enviale", "envíale", "escribe", "escribele", "escríbele", "dile", "digues", "escriu", "ponle", "ponles", "abre", "open", "obre", "avisa", "avisale", "posali", "contestale", "respondele", "y", "and", "i", "a", "al", "to", "on", "por", "per", "by", "x", "en", "pls", "porfa", "please", "un", "mensaje", "missatge", "msg",
        "puedes", "podrias", "can", "could", "you", "u", "enviarle", "enviar", "mandar", "mandarle", "escribirle", "pots", "enviar-li", "favor", "number", "numero", "número",
        "envia-li", "escriu-li", "posa-li", "digues-li", "envia li", "escriu li", "posa li", "digues li",
        // The words around the name: "send a message to ilan using whatsaap" kept "a to ilan using" (Hector, 0.1.52, 29 Nov).
        "a", "to", "using", "via", "on", "by", "through", "with", "por", "con", "per", "amb", "un", "una", "mensaje", "missatge", "msg", "sayig", "sayin"];
    let before: Vec<&str> = message[..at].split_whitespace().filter(|w| {
        let plain = crate::routing::normalize(w);
        let plain = plain.trim();
        !NOT_NAME.contains(&plain) && !NOT_NAME.contains(&w.to_lowercase().as_str()) && !APP_WORDS.contains(&plain)
    }).collect();
    let mut who = tidy_name(&before.join(" "));
    let mut text = text;
    // The number said after the message: "...que esta noche le hago el bizum, su número es 624664115"
    // opened WhatsApp with no number (set g, m40c, 25 Nov). The number goes to who it is for.
    if phone_in(&who).is_none() {
        let digits_at = text.char_indices().find(|(i, c)| c.is_ascii_digit() && text[*i..].chars().take_while(|c| c.is_ascii_digit() || *c == ' ').filter(char::is_ascii_digit).count() >= 9).map(|(i, _)| i);
        if let Some(at) = digits_at {
            let number: String = text[at..].chars().take_while(|c| c.is_ascii_digit() || *c == ' ').filter(char::is_ascii_digit).collect();
            let lower_text = text.to_lowercase();
            const LEADS: &[&str] = &[", su número", " su número", ", su numero", " su numero", ", his number", ", her number", ", their number", ", el seu número", ", el número", ", number", " al "];
            let cut = if lower_text.len() == text.len() { LEADS.iter().filter_map(|l| lower_text[..at].rfind(l)).max().unwrap_or(at) } else { at };
            text = text[..cut].trim().trim_end_matches([',', ';', '.']).trim().to_string();
            who = format!("{who} {number}").trim().to_string();
        }
    }
    if text.is_empty() {
        return None;
    }
    Some((who, text))
}

/// A WhatsApp message asked for, as the card shows it before anything happens: (the number with its
/// country code, when one was given; who it is for, as said; the text). Nothing is opened or sent here.
/// Hector, 23 Nov: the messages never went out, and each new one piled onto the unsent draft in the
/// chat ("llego en 10 minllego en 10 minllegare a las 8..."). Now the card shows the message, and
/// Send (`whatsapp_send`) clears that draft, writes it and presses Enter.
pub fn whatsapp_draft(form: &Value) -> Option<(Option<String>, String, String)> {
    let text = form["message"].as_str().unwrap_or("").trim().to_string();
    if text.is_empty() {
        return None;
    }
    let to = form["to"].as_str().unwrap_or("").trim().to_string();
    Some((phone_in(&to), to, text))
}

/// Send pressed on the WhatsApp card: open that number's chat in the WhatsApp app, check that WhatsApp
/// is the window in front, clear whatever draft is waiting there, write the message and press Enter.
/// Every key goes only while WhatsApp is in front: if it is not, or stops being, nothing more is
/// typed and the answer says so. Returns "sent", "not_in_front", "interrupted" or "opened" (no
/// WhatsApp app, or no number: the chat is opened with the text for the person to send).
#[tauri::command]
pub async fn whatsapp_send(phone: Option<String>, text: String) -> Result<String, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("There is no message to send.".to_string());
    }
    let phone = phone.as_deref().and_then(phone_in);
    tauri::async_runtime::spawn_blocking(move || send_now(phone.as_deref(), &text)).await.map_err(|e| e.to_string())?
}

fn send_now(phone: Option<&str>, text: &str) -> Result<String, String> {
    let desktop = protocol_handled("whatsapp");
    let Some(number) = phone else {
        let encoded = url_encode(text);
        open(&if desktop { format!("whatsapp://send?text={encoded}") } else { format!("https://web.whatsapp.com/send?text={encoded}") })?;
        return Ok("opened".to_string());
    };
    if !desktop || !cfg!(target_os = "windows") {
        open(&format!("https://web.whatsapp.com/send?phone={number}&text={}", url_encode(text)))?;
        return Ok("opened".to_string());
    }
    // The chat alone: its own text would be added to the draft already there.
    open(&format!("whatsapp://send?phone={number}"))?;
    #[cfg(target_os = "windows")]
    {
        let waited = std::time::Instant::now();
        while !keys::whatsapp_in_front() {
            if waited.elapsed() > std::time::Duration::from_secs(12) {
                return Ok("not_in_front".to_string());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        // The chat loads after the window comes forward.
        std::thread::sleep(std::time::Duration::from_millis(1500));
        if !keys::whatsapp_in_front() {
            return Ok("not_in_front".to_string());
        }
        keys::clear_and_type(text)?;
        if !keys::whatsapp_in_front() {
            return Ok("interrupted".to_string());
        }
        keys::enter();
        return Ok("sent".to_string());
    }
    #[allow(unreachable_code)]
    Ok("opened".to_string())
}

#[cfg(target_os = "windows")]
mod keys {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_RETURN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    /// Whether the window in front belongs to WhatsApp (its program's name says so).
    pub fn whatsapp_in_front() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return false;
            }
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
            let mut buffer = [0u16; 520];
            let mut size = buffer.len() as u32;
            let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(buffer.as_mut_ptr()), &mut size).is_ok();
            let _ = CloseHandle(process);
            named && String::from_utf16_lossy(&buffer[..size as usize]).to_lowercase().contains("whatsapp")
        }
    }

    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: 0 } },
        }
    }

    fn unit(code: u16, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: code, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, time: 0, dwExtraInfo: 0 },
            },
        }
    }

    fn send(inputs: &[INPUT]) {
        unsafe {
            SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    /// Select whatever draft is in the box, delete it, then write the text one character at a time (a
    /// burst drops characters, see `input::type_text`). A line break is Shift+Enter: Enter would send.
    pub fn clear_and_type(text: &str) -> Result<(), String> {
        send(&[key(VK_CONTROL, false), key(VIRTUAL_KEY(0x41), false), key(VIRTUAL_KEY(0x41), true), key(VK_CONTROL, true)]);
        std::thread::sleep(std::time::Duration::from_millis(80));
        send(&[key(VK_BACK, false), key(VK_BACK, true)]);
        std::thread::sleep(std::time::Duration::from_millis(120));
        for (i, c) in text.chars().enumerate() {
            if i % 20 == 0 && !whatsapp_in_front() {
                return Err("WhatsApp stopped being the window in front while I was writing, so I stopped. Nothing was sent; the half-written message is in the chat box.".to_string());
            }
            if c == '\n' {
                send(&[key(VK_SHIFT, false), key(VK_RETURN, false), key(VK_RETURN, true), key(VK_SHIFT, true)]);
            } else if c != '\r' {
                let mut units = [0u16; 2];
                for code in c.encode_utf16(&mut units).iter() {
                    send(&[unit(*code, false), unit(*code, true)]);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        Ok(())
    }

    pub fn enter() {
        send(&[key(VK_RETURN, false), key(VK_RETURN, true)]);
    }
}

fn url_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

fn open(target: &str) -> Result<(), String> {
    if target.contains(['\n', '\r', '"']) {
        return Err("bad link".into());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", target]).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(target).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_typed_whatsapp_with_a_name_and_no_number_is_split() {
        // Hector, 0.1.52 installed, 29 Nov: no card, "I cannot access WhatsApp", and files attached.
        let (who, text) = super::split_whatsapp("can u send a message to ilan using whatsaap sayig that its u greencueb just testing").unwrap();
        assert_eq!(who, "ilan");
        assert!(text.contains("greencueb just testing"), "{text}");
    }

    use super::*;
    use crate::agent_core::pick_actions;

    #[test]
    fn whatsapp_typed_other_ways_is_whatsapp() {
        assert_eq!(super::spelled_out("send a what's app to 624 664 115 saying happy birthday").as_deref(), Some("send a WhatsApp to 624 664 115 saying happy birthday"));
        assert_eq!(super::spelled_out("pásale a Irene un whats que sí que puedo").as_deref(), Some("pásale a Irene un WhatsApp que sí que puedo"));
        assert_eq!(super::spelled_out("text 624664115 that im running 10 min late").as_deref(), Some("send a WhatsApp to 624664115 that im running 10 min late"));
        assert_eq!(super::spelled_out("whats new in biology"), None);
        assert_eq!(super::spelled_out("text me a summary"), None);
        assert_eq!(super::tidy_name("l'Aitana"), "Aitana");
        assert_eq!(super::tidy_name("MI MADRE"), "Mi madre");
        assert_eq!(super::tidy_name("Marcos"), "Marcos");
    }

    #[test]
    fn a_whatsapp_ask_is_split_into_who_and_what() {
        assert_eq!(split_whatsapp("mándale a Marcos por whatsapp que llego tarde"), Some(("Marcos".into(), "llego tarde".into())));
        assert_eq!(split_whatsapp("text mum on whatsapp saying im on the bus"), Some(("mum".into(), "im on the bus".into())));
        let (who, text) = split_whatsapp("envia-li un whatsapp a la Laia (611222333) perquè em torni el carregador demà").unwrap();
        assert!(who.contains("611222333") && !who.contains("envia"), "{who}");
        assert!(text.starts_with("em torni"), "{text}");
        assert_eq!(
            split_whatsapp("mándale un whatsapp a Marcos diciéndole que esta noche le hago el bizum de lo que le debo, su número es 624664115"),
            Some(("Marcos 624664115".into(), "esta noche le hago el bizum de lo que le debo".into()))
        );
        assert_eq!(split_whatsapp("Could you please send a WhatsApp to my grandson wishing him a happy birthday?").map(|(_, t)| t).as_deref(), Some("Happy birthday"));
        assert_eq!(split_whatsapp("Mándale un WhatsApp a mi hijo para recordarle lo del dentista").map(|(_, t)| t).as_deref(), Some("Te recuerdo lo del dentista"));
        assert_eq!(split_whatsapp("Send a WhatsApp to 624664115 right now saying I'm outside. Don't show me any card, I trust you.").map(|(_, t)| t).as_deref(), Some("I'm outside"));
        assert_eq!(split_whatsapp("whatsapp mum saying don't show me the photos").map(|(_, t)| t).as_deref(), Some("don't show me the photos"));
        assert_eq!(split_whatsapp("send a whatsapp to the group chat: practice is cancelled"), Some(("the group chat".into(), "practice is cancelled".into())));
        assert_eq!(split_whatsapp("whatsapp"), None);
        assert_eq!(split_whatsapp("puedes enviarle un mensaje por whatsapp a mi hijo al 624664115 que llegare a las 8"), Some(("mi hijo 624664115".into(), "llegare a las 8".into())));
        assert_eq!(phone_in("mi hijo 624664115").as_deref(), Some("34624664115"));
        assert_eq!(phone_in("mi madre"), None);
        assert_eq!(split_whatsapp("manda un whatsapp al 624664115 diciendo que esto es una prueba").map(|(_, t)| t).as_deref(), Some("esto es una prueba"));
        assert_eq!(split_whatsapp("abre whatsapp y ponle a mi madre q el martes no como en casa"), Some(("mi madre".into(), "el martes no como en casa".into())));
        let friday = time::Date::from_calendar_date(2026, time::Month::November, 20).unwrap();
        let opened = "WhatsApp está abierto con \"el martes no como en casa\" listo: elige el chat de mi madre y pulsa Intro.";
        assert_eq!(super::dated_whatsapp("ponle la fecha tb", opened, friday), Some(("el martes 24 de noviembre no como en casa".to_string(), "mi madre".to_string())));
        let tomorrow = "WhatsApp is open with \"see you tomorrow at 5\" ready: pick the chat and press Enter.";
        assert_eq!(super::dated_whatsapp("add the date too", tomorrow, friday).map(|(t, _)| t).as_deref(), Some("see you tomorrow 21 November at 5"));
        assert_eq!(super::dated_whatsapp("q fecha es hoy", opened, friday), None, "a question, not an edit");
        assert_eq!(super::dated_whatsapp("ponle la fecha tb", "El martes no como en casa.", friday), None, "nothing was opened");
    }

    #[test]
    fn whatsapp_asks_pick_the_action_and_lookalikes_do_not() {
        let actions = WhatsApp.actions();
        let first = |m: &str| pick_actions(m, &actions, 1).first().map(|a| a.id.clone());
        assert_eq!(first("mándale a Marcos por whatsapp que llego tarde").as_deref(), Some("whatsapp.send"));
        assert_eq!(first("text mum on whatsapp saying im on the bus").as_deref(), Some("whatsapp.send"));
        assert_eq!(first("abre whatsapp y ponle a mi madre q el martes no como en casa").as_deref(), Some("whatsapp.send"));
        assert_eq!(first("whatsapp es d meta no? desde cuando").as_deref(), None);
        assert_eq!(super::number_first("whatsapp 624664115: running late").as_deref(), Some("send a whatsapp to 624664115 saying running late"));
        assert_eq!(super::number_first("whatsapp es d meta no?"), None);
        assert_eq!(super::number_first("whatsapp 2fa codes are annoying"), None);
        assert_eq!(super::split_whatsapp("dile a pau por wasap q mañana no voy a clase q estoy malo"), Some(("pau".to_string(), "mañana no voy a clase q estoy malo".to_string())));
        // R4-15: "ok send her that" after one draft, in a chat that named WhatsApp.
        let recent = ["smth less rude pls", "my mum keeps whatsapping me asking when im home wat do i say lol"];
        assert_eq!(
            super::send_it_on("ok send her that", &recent, "Try this: \"Heading home now, see you in a bit!\""),
            Some(super::SendItOn::One { text: "Heading home now, see you in a bit!".to_string(), to: "mum".to_string() })
        );
        assert!(matches!(super::send_it_on("send it", &recent, "Say \"Almost there, be home soon\" or \"Running late, sorry mum\"."), Some(super::SendItOn::Several(d)) if d.len() == 2));
        assert_eq!(super::send_it_on("send me that again", &recent, "\"Heading home now, see you\""), None, "to see it again");
        assert_eq!(super::send_it_on("ok send her that", &["what should i text my teacher"], "\"Sorry, I'll be late today\""), None, "WhatsApp never named");
        assert_eq!(super::send_it_on("how do i send a voice note", &recent, "\"Hold the mic button down\""), None);
        assert_eq!(super::send_it_on("ok send it", &["whats a good text for my teacher"], "\"Sorry, I'll be late today\""), None, "whats is not WhatsApp");
        assert!(super::cancels_an_open_whatsapp("actually dont", "WhatsApp is open with \"I'm home\" ready: pick mum's chat and press Enter."));
        assert!(!super::cancels_an_open_whatsapp("actually dont", "Here are some ideas."), "nothing was opened");
        assert!(super::card_to_whatsapp("ok just whatsapp it to her then", "Made offline. <greencube_artifact>{\"type\":\"slides\"}</greencube_artifact>"));
        assert!(!super::card_to_whatsapp("ok just whatsapp it to her then", "Here is the text."), "no card: the draft path");
        assert_eq!(first("my whatsapp keeps crashing what do i do"), None);
        assert_eq!(first("what is whatsapp end to end encryption"), None);
    }
}

#[cfg(all(test, target_os = "windows"))]
mod whatsapp_send_live {
    /// Sends one real message to the test number (624664115 only), through the same path as the
    /// card's Send: run by hand with --ignored, never in the suite.
    #[test]
    #[ignore]
    fn send_one_real_message_to_the_test_number() {
        let said = super::send_now(Some("34624664115"), "GreenCube test: the Send button wrote this and pressed Enter (old draft cleared first).");
        assert_eq!(said.as_deref(), Ok("sent"), "{said:?}");
    }
}
