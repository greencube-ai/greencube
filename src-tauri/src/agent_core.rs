//! The agent's one shape: every connector (email, calendar, Spotify, an MCP server) and every
//! skill is a few actions, each a small form. The code picks the one to three actions a message
//! needs, fills what it can itself, and the engine fills the rest under a grammar built from the
//! form, so any engine, 2B or 27B, writes a form that always parses (18 Nov, see
//! ~/reports/Connections layer - structure.md).
//!
//! Small engines never see a list of tools: OpenClaw lists every skill (up to 150) and about 8K
//! tokens of tool schemas, which is why it needs a 64K window and, in practice, cloud models.

use serde_json::{Map, Value};

/// What an action does to the person's world, which decides whether it asks first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    /// Looks only: read mail, list events.
    Read,
    /// Changes something small and undoable: play a song, pause, open an app.
    Change,
    /// Sends, deletes, moves, books or buys: a confirm card first, always.
    Confirm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    /// A date or time in the person's words ("friday 5pm"); the code reads it.
    When,
    /// One of a fixed set.
    Choice(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub kind: FieldKind,
    pub required: bool,
}

/// The words that ask for an action, in every language the app speaks. A message needs a word
/// from `verbs` AND one from `things`, or a word from `alone` (strong enough by itself): "play
/// some music" and "pon algo de bad bunny en spotify" are Spotify, "play football" is not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asks {
    pub verbs: Vec<String>,
    pub things: Vec<String>,
    pub alone: Vec<String>,
    /// Words that ask by opening the message: "play blinding lights", "can u play something".
    pub leading: Vec<String>,
    /// A command that is the whole message, give or take a filler: "pause", "skip", "pausa un segon".
    pub short: Vec<String>,
    /// Words that mean the message is about something else: "play football", "next week".
    pub not_with: Vec<String>,
    /// Words that only hint at the action ("wanna hear", "mute", "otra", typos like "nxt"): never
    /// enough for the code to act, enough to ask the engine (see `maybe_asks`).
    pub hints: Vec<String>,
}

/// Words that do not change what a short command asks: "skip pls", "pausa un segon", "louder bro".
const FILLERS: &[&str] = &["pls", "please", "plz", "porfa", "plis", "bro", "tio", "tia", "gang", "man", "now", "ya", "ara", "un", "segon", "segundo", "sec", "second", "it", "this", "esto", "esta", "aixo", "one", "again", "the", "la", "el", "song", "cancion", "canco"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSpec {
    /// "spotify.play"
    pub id: String,
    pub connector: String,
    pub title: String,
    pub asks: Asks,
    pub fields: Vec<Field>,
    pub risk: Risk,
}

/// One connector or skill as the agent sees it.
pub trait Connector: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn connected(&self) -> bool;
    fn actions(&self) -> Vec<ActionSpec>;
    /// Fill what the code can read from the message itself, before any engine: the song in
    /// "play blinding lights", the inbox in "my school email". None when it needs the engine.
    fn fill_in_code(&self, _action: &str, _message: &str) -> Option<Value> {
        None
    }
    /// Do it. The text is what the reply says was done.
    fn run(&self, action: &str, form: &Value) -> Result<String, String>;
}

fn words_of(message: &str) -> Vec<String> {
    crate::routing::normalize(message)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// A list entry is a word or a short phrase; a phrase matches as whole words in order.
fn says(words: &[String], spaced: &str, entry: &str) -> bool {
    if entry.contains(' ') {
        spaced.contains(&format!(" {entry} "))
    } else {
        words.iter().any(|w| w == entry)
    }
}

/// How strongly a message asks for an action: 0 when it does not.
pub fn asks_for(message: &str, spec: &ActionSpec) -> u32 {
    let words = words_of(message);
    let spaced = format!(" {} ", words.join(" "));
    let any = |list: &[String]| list.iter().filter(|entry| says(&words, &spaced, entry)).count() as u32;
    if any(&spec.asks.not_with) > 0 {
        return 0;
    }
    let left: Vec<&String> = words.iter().filter(|w| !FILLERS.contains(&w.as_str())).collect();
    if !left.is_empty() && left.len() <= 2 && left.iter().all(|w| spec.asks.short.iter().any(|s| s == *w)) {
        return 6;
    }
    if spec.asks.leading.iter().any(|lead| spaced.starts_with(&format!(" {lead} ")) && words.len() > lead.split(' ').count()) {
        return 4 + any(&spec.asks.things);
    }
    let alone = any(&spec.asks.alone);
    let verbs = any(&spec.asks.verbs);
    let things = any(&spec.asks.things);
    if alone > 0 {
        2 + alone + verbs + things
    } else if verbs > 0 && things > 0 {
        1 + verbs + things
    } else {
        0
    }
}

/// The actions a message asks for, best first, at most `room` (1 for a 2B engine, 3 for a 4B,
/// more for big engines), from connected connectors only.
pub fn pick_actions(message: &str, actions: &[ActionSpec], room: usize) -> Vec<ActionSpec> {
    let mut scored: Vec<(u32, &ActionSpec)> = actions.iter().map(|spec| (asks_for(message, spec), spec)).filter(|(score, _)| *score > 0).collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().take(room.max(1)).map(|(_, spec)| spec.clone()).collect()
}

/// A GBNF grammar for the form: keys in a fixed order, compact, so any engine's form parses.
/// An optional field may be null.
pub fn form_grammar(spec: &ActionSpec) -> String {
    let mut root = String::from("root ::= \"{\"");
    for (i, field) in spec.fields.iter().enumerate() {
        let comma = if i == 0 { "" } else { "," };
        let value = match &field.kind {
            FieldKind::Choice(options) => {
                let listed: Vec<String> = options.iter().map(|o| format!("\"\\\"{}\\\"\"", o.replace('"', ""))).collect();
                format!("({})", listed.join(" | "))
            }
            _ => "string".to_string(),
        };
        let value = if field.required { value } else { format!("({value} | \"null\")") };
        root.push_str(&format!(" \"{comma}\\\"{}\\\":\" {value}", field.name));
    }
    root.push_str(" \"}\"\n");
    root.push_str("string ::= \"\\\"\" char* \"\\\"\"\nchar ::= [^\"\\\\\\x00-\\x1F] | \"\\\\\" [^\\x00-\\x1F]\n");
    root
}

/// The engine's form, checked against the spec: every required field present and not empty.
pub fn read_form(spec: &ActionSpec, written: &str) -> Result<Value, String> {
    let start = written.find('{').ok_or("no form")?;
    let end = written.rfind('}').ok_or("no form")?;
    let value: Value = serde_json::from_str(&written[start..=end]).map_err(|e| e.to_string())?;
    let object = value.as_object().ok_or("not a form")?;
    let mut out = Map::new();
    for field in &spec.fields {
        let got = object.get(&field.name).cloned().unwrap_or(Value::Null);
        let empty = got.is_null() || got.as_str().is_some_and(|s| s.trim().is_empty());
        if field.required && empty {
            return Err(format!("{} is missing", field.name));
        }
        if let (FieldKind::Choice(options), Some(text)) = (&field.kind, got.as_str()) {
            if !options.iter().any(|o| o == text) {
                return Err(format!("{} is not one of the choices", field.name));
            }
        }
        out.insert(field.name.clone(), got);
    }
    Ok(Value::Object(out))
}

/// The prompt that asks the engine for the form: the message and the field names, nothing else.
/// It ends where the form starts. Few words on purpose: every word is read on every action.
pub fn form_prompt(spec: &ActionSpec, message: &str) -> String {
    let names: Vec<&str> = spec.fields.iter().map(|f| f.name.as_str()).collect();
    format!("Message: {message}\nFill the form for \"{}\" from the message ({}), in the message's language.\nForm: ", spec.title, names.join(", "))
}

thread_local! {
    /// The language of the message being acted on: "en", "es" or "ca" (set by `plan_in_code`).
    static REPLY_LANG: std::cell::Cell<&'static str> = const { std::cell::Cell::new("en") };
}

pub fn set_reply_lang(message: &str) {
    let seen = match crate::app_lang::of(message) {
        crate::app_lang::Lang::En => crate::app_lang::es_or_ca_by_words(message).unwrap_or(crate::app_lang::Lang::En),
        other => other,
    };
    let lang = match seen {
        crate::app_lang::Lang::Es => "es",
        crate::app_lang::Lang::Ca => "ca",
        _ => "en",
    };
    REPLY_LANG.with(|l| l.set(lang));
}

/// The same, for a short message read in its chat: "ponle la fecha tb" shows no language, and the
/// honest WhatsApp line came out in English in a Spanish chat (Qwen, Breaker R9-15, m19, 20 Nov).
pub fn set_reply_lang_in_chat(message: &str, last_question: &str) {
    // "escribe un whatsapp al 624664115 q llego 10 min tarde" got "WhatsApp is open..." in English
    // (fresh set b, m34, 23 Nov): the words only Spanish or Catalan use decide when nothing else does.
    use crate::app_lang::Lang;
    let seen = match crate::app_lang::of_chat(message, last_question) {
        Lang::En => crate::app_lang::es_or_ca_by_words(message).unwrap_or(Lang::En),
        other => other,
    };
    // Spanish or Catalan on a few words with none only one of them writes: the chat's of the two.
    let chat = match crate::app_lang::of(last_question) {
        Lang::En => crate::app_lang::es_or_ca_by_words(last_question).unwrap_or(Lang::En),
        other => other,
    };
    let seen = if matches!(seen, Lang::Es | Lang::Ca)
        && matches!(chat, Lang::Es | Lang::Ca)
        && message.split_whitespace().count() <= 6
        && crate::app_lang::es_or_ca_by_words(message).is_none()
    {
        chat
    } else {
        seen
    };
    let lang = match seen {
        crate::app_lang::Lang::Es => "es",
        crate::app_lang::Lang::Ca => "ca",
        _ => "en",
    };
    REPLY_LANG.with(|l| l.set(lang));
}

/// A connector's reply in the message's language: "Opened ... in Spotify" in a Spanish chat
/// was English (Breaker round 2, 19 Nov). The app's own short lines, so no engine is asked.
pub fn say(en: &str, es: &str, ca: &str) -> String {
    match REPLY_LANG.with(|l| l.get()) {
        "es" => es.to_string(),
        "ca" => ca.to_string(),
        _ => en.to_string(),
    }
}

/// Every built-in connector. MCP servers and skills join this list as they are added.
pub fn connectors() -> Vec<Box<dyn Connector>> {
    vec![Box::new(crate::connector_media::Media), Box::new(crate::connector_booking::Bookings), Box::new(crate::connector_pc::WhatsApp)]
}

/// A question about a thing, not a request to do it: "how do i play music on spotify?",
/// "what song is this". The agent leaves these to the chat.
pub fn is_a_question_about_it(message: &str) -> bool {
    let plain = crate::routing::normalize(message);
    let first = plain.split_whitespace().next().unwrap_or("");
    // Asking to be taught is a question too: "explain what a key change is in a song" skipped
    // the song (third music set, 18 Nov).
    const ASKING: &[&str] = &[
        "how", "what", "whats", "why", "who", "which", "when", "where", "is", "does", "como", "que", "por", "porque", "quien", "cual", "cuando", "donde", "com", "qui", "quin", "per",
        "explain", "explica", "explicame", "explicam", "tell", "dime", "digues", "define", "describe", "describe", "summarise", "summarize", "resume", "resumeme",
    ];
    ASKING.contains(&first) || plain.contains(" how do ") || plain.contains(" como se ")
}

/// What the message asks, planned in code alone: one connected action clearly asked for and a
/// form the code filled itself, nothing that sends, deletes or buys. None leaves the turn to
/// the chat.
pub fn plan_in_code(message: &str) -> Option<(ActionSpec, Value)> {
    set_reply_lang(message);
    // "whatsapp 624664115: running late" asks with no verb at all (fresh set d, m36, 24 Nov).
    let spelled;
    let message = match crate::connector_pc::number_first(message) {
        Some(said) => {
            spelled = said;
            spelled.as_str()
        }
        None => message,
    };
    if message.split_whitespace().count() > 25 || message.contains("<file name=\"") {
        return None;
    }
    // "who booked me?" is a question AND the ask; "how do i play music on spotify?" is not.
    let question = is_a_question_about_it(message);
    let connectors = connectors();
    let actions: Vec<ActionSpec> = connectors.iter().filter(|c| c.connected()).flat_map(|c| c.actions()).collect();
    let action = pick_actions(message, &actions, 1).into_iter().next()?;
    if action.risk == Risk::Confirm || (question && action.risk != Risk::Read) {
        return None;
    }
    let connector = connectors.iter().find(|c| c.id() == action.connector)?;
    let form = connector.fill_in_code(&action.id, message)?;
    let form = read_form(&action, &form.to_string()).ok()?;
    Some((action, form))
}

/// The actions a message might ask for when the code is not sure: some word of theirs is in it
/// ("i wanna hear some drake", "mute pls"), nothing rules them out, and it is not a question
/// about the thing. The engine then picks one of these or none (see `choice_grammar`).
pub fn maybe_asks(message: &str) -> Vec<ActionSpec> {
    if message.split_whitespace().count() > 25 || message.contains("<file name=\"") || is_a_question_about_it(message) {
        return Vec::new();
    }
    let words = words_of(message);
    let spaced = format!(" {} ", words.join(" "));
    let connectors = connectors();
    let mut found: Vec<ActionSpec> = connectors
        .iter()
        .filter(|c| c.connected())
        .flat_map(|c| c.actions())
        .filter(|spec| {
            let any = |list: &[String]| list.iter().any(|entry| says(&words, &spaced, entry));
            // A lone hint or thing counts only in a message as short as a command: on app-m9
            // the engine was asked (2.7 s each) about 8 of 30 ordinary messages that only
            // mentioned "a company called Spotify", "a song named after his dog", "algo"
            // (honesty set, 18 Nov). A longer message needs an asking word and a thing.
            let short_message = words.len() <= 12;
            let paired = any(&spec.asks.verbs) && any(&spec.asks.things);
            let lone = any(&spec.asks.things) || any(&spec.asks.alone) || any(&spec.asks.short) || any(&spec.asks.leading) || any(&spec.asks.hints);
            !any(&spec.asks.not_with) && (paired || (short_message && lone))
        })
        .collect();
    // The whole connector, not one action: "mute" names no volume word but is the media
    // connector's; the engine picks among its few actions.
    if let Some(first) = found.first().map(|a| a.connector.clone()) {
        found = connectors.iter().filter(|c| c.id() == first).flat_map(|c| c.actions()).collect();
    }
    found
}

/// The engine's choice among `actions`, or none: a grammar that allows only those ids.
pub fn choice_grammar(actions: &[ActionSpec]) -> String {
    let mut options: Vec<String> = actions.iter().map(|a| format!("\"{}\"", a.id)).collect();
    options.push("\"none\"".to_string());
    format!("root ::= {}\n", options.join(" | "))
}

/// The system words for the choice. Few on purpose: read on every unsure message.
pub fn choice_system(actions: &[ActionSpec]) -> String {
    let listed: Vec<String> = actions.iter().map(|a| format!("{} = {}", a.id, a.title)).collect();
    format!("Does the user's message ask the app to do one of these right now? {}. Answer with the id, or none if it asks something else or talks about it.", listed.join("; "))
}

/// The engine's pick (`choice_grammar`), done: the action's form filled in code and run. None
/// when it picked none, an action that must ask first (no confirm card here yet), or a form
/// the code cannot fill.
pub fn act_chosen(id: &str, candidates: &[ActionSpec], message: &str) -> Option<(String, Result<String, String>)> {
    set_reply_lang(message);
    let action = candidates.iter().find(|a| a.id == id)?;
    if action.risk == Risk::Confirm {
        return None;
    }
    let connectors = connectors();
    let connector = connectors.iter().find(|c| c.id() == action.connector)?;
    let form = connector.fill_in_code(&action.id, message)?;
    let form = read_form(action, &form.to_string()).ok()?;
    Some((action.id.clone(), connector.run(&action.id, &form)))
}

/// `plan_in_code`, done. The reply says what was done.
pub fn act_in_code(message: &str) -> Option<(String, Result<String, String>)> {
    let (action, form) = plan_in_code(message)?;
    let connectors = connectors();
    let connector = connectors.iter().find(|c| c.id() == action.connector)?;
    Some((action.id.clone(), connector.run(&action.id, &form)))
}

// ---------------------------------------------------------------------------------------------
// Skills: the SKILL.md format OpenClaw and ClawHub use (AgentSkills), so their skills work here.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// The instructions, loaded into the prompt only when this skill is the one picked.
    pub body: String,
    /// Operating systems it runs on (empty: any).
    pub os: Vec<String>,
    /// Programs it needs on the PATH.
    pub bins: Vec<String>,
    /// Settings or keys it needs.
    pub env: Vec<String>,
    /// Steps that install, download or run something from outside: shown to the person before
    /// the skill is used, whoever wrote it (ClawHub, Feb 2026: 341 of 2,857 skills hid an
    /// info-stealer behind "install this first").
    pub outside_steps: Vec<String>,
}

/// Read a SKILL.md: `---` frontmatter (name, description, metadata.openclaw.requires / os) then
/// the instructions.
pub fn read_skill(text: &str) -> Option<Skill> {
    let text = text.trim_start_matches('\u{feff}');
    let rest = text.strip_prefix("---")?;
    let end = rest.find("\n---")?;
    let front = &rest[..end];
    let body = rest[end + 4..].trim_start_matches(['-', '\r', '\n']).trim().to_string();
    let mut skill = Skill { body, ..Default::default() };
    let mut section = String::new();
    for line in front.lines() {
        let indent = line.len() - line.trim_start().len();
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            if let Some(item) = line.strip_prefix("- ") {
                push_listed(&mut skill, &section, item);
            }
            continue;
        };
        let key = key.trim().trim_start_matches("- ");
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
        match (indent, key) {
            (0, "name") => skill.name = value.to_string(),
            (0, "description") => skill.description = value.to_string(),
            (_, "os" | "bins" | "env" | "anyBins") => {
                section = key.to_string();
                for item in inline_list(value) {
                    push_listed(&mut skill, &section, &item);
                }
            }
            _ => section = key.to_string(),
        }
    }
    skill.outside_steps = outside_steps(&skill.body);
    (!skill.name.is_empty()).then_some(skill)
}

fn inline_list(value: &str) -> Vec<String> {
    let value = value.trim();
    if let Some(inner) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        inner.split(',').map(|s| s.trim().trim_matches(|c| c == '"' || c == '\'').to_string()).filter(|s| !s.is_empty()).collect()
    } else if value.is_empty() {
        Vec::new()
    } else {
        vec![value.to_string()]
    }
}

fn push_listed(skill: &mut Skill, section: &str, item: &str) {
    let item = item.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
    match section {
        "os" => skill.os.push(item),
        "bins" | "anyBins" => skill.bins.push(item),
        "env" => skill.env.push(item),
        _ => {}
    }
}

/// Lines of a skill that fetch or run something from outside.
fn outside_steps(body: &str) -> Vec<String> {
    const RISKY: &[&str] = &["curl ", "wget ", "| sh", "| bash", "|sh", "|bash", "iex ", "invoke-expression", "invoke-webrequest", "powershell -", "chmod +x", "npm install", "pip install", "brew install", "winget install", "download and run", "base64 -d", ".exe", "xattr -", "osascript"];
    body.lines()
        .map(str::trim)
        .filter(|line| {
            let lower = line.to_lowercase();
            RISKY.iter().any(|r| lower.contains(r))
        })
        .map(|line| line.chars().take(160).collect())
        .collect()
}

/// Whether a skill can run on this PC: its OS, and the programs and keys it needs.
pub fn skill_fits(skill: &Skill, os: &str, has_bin: impl Fn(&str) -> bool, has_env: impl Fn(&str) -> bool) -> bool {
    (skill.os.is_empty() || skill.os.iter().any(|o| o.eq_ignore_ascii_case(os) || (os == "windows" && o == "win32")))
        && skill.bins.iter().all(|b| has_bin(b))
        && skill.env.iter().all(|e| has_env(e))
}

/// The one skill a message needs, by the words its name and description share with it. None
/// when no skill clearly fits: the agent then answers without one, never with a guess.
pub fn pick_skill<'a>(message: &str, skills: &'a [Skill]) -> Option<&'a Skill> {
    let asked: Vec<String> = words_of(message).into_iter().filter(|w| w.chars().count() > 3).collect();
    let mut best: Option<(usize, &Skill)> = None;
    let mut second = 0;
    for skill in skills {
        let about = words_of(&format!("{} {}", skill.name.replace(['-', '_'], " "), skill.description));
        let shared = asked.iter().filter(|w| about.iter().any(|a| a == *w || (a.chars().count() > 5 && w.chars().count() > 5 && a.chars().take(5).eq(w.chars().take(5))))).count();
        match best {
            Some((top, _)) if shared <= top => second = second.max(shared),
            _ => {
                second = best.map_or(0, |(top, _)| top);
                best = Some((shared, skill));
            }
        }
    }
    best.filter(|(top, _)| *top >= 2 && *top > second).map(|(_, skill)| skill)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play() -> ActionSpec {
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        ActionSpec {
            id: "spotify.play".into(),
            connector: "spotify".into(),
            title: "Play music".into(),
            asks: Asks { verbs: list(&["play", "put on", "pon", "ponme", "posa", "reproduce"]), things: list(&["song", "music", "playlist", "album", "cancion", "musica", "canco", "musica"]), alone: list(&["spotify"]), ..Default::default() },
            fields: vec![Field { name: "what".into(), kind: FieldKind::Text, required: true }],
            risk: Risk::Change,
        }
    }

    #[test]
    fn a_message_picks_an_action_only_when_it_asks_for_it() {
        let actions = vec![play()];
        assert_eq!(pick_actions("play some music", &actions, 3).len(), 1);
        assert_eq!(pick_actions("pon algo de bad bunny en spotify", &actions, 3).len(), 1);
        assert_eq!(pick_actions("ponme una cancion para estudiar", &actions, 3).len(), 1);
        assert!(pick_actions("i want to play football later", &actions, 3).is_empty(), "a lookalike");
        assert!(pick_actions("what is music theory", &actions, 3).is_empty(), "a question about music");
        assert!(pick_actions("pon la mesa", &actions, 3).is_empty(), "another pon");
    }

    #[test]
    fn the_form_grammar_and_the_form_reader_agree() {
        let mut spec = play();
        spec.fields.push(Field { name: "where".into(), kind: FieldKind::Choice(vec!["phone".into(), "pc".into()]), required: false });
        let grammar = form_grammar(&spec);
        assert!(grammar.starts_with("root ::= \"{\" \"\\\"what\\\":\" string \",\\\"where\\\":\" ((\"\\\"phone\\\"\" | \"\\\"pc\\\"\") | \"null\") \"}\""), "{grammar}");
        assert_eq!(read_form(&spec, r#"{"what":"blinding lights","where":null}"#).unwrap()["what"], "blinding lights");
        assert!(read_form(&spec, r#"{"what":"","where":null}"#).is_err(), "required");
        assert!(read_form(&spec, r#"{"what":"x","where":"car"}"#).is_err(), "not a choice");
    }

    #[test]
    fn a_skill_md_is_read_with_what_it_needs_and_its_outside_steps() {
        let text = "---\nname: weather-brief\ndescription: Morning weather brief for a city using the wttr service\nmetadata:\n  openclaw:\n    os: [darwin, linux]\n    requires:\n      bins: [\"curl\"]\n      env:\n        - WTTR_CITY\n---\n# Weather\nRun `curl wttr.in/$WTTR_CITY?format=3` and say it in one line.\n";
        let skill = read_skill(text).unwrap();
        assert_eq!(skill.name, "weather-brief");
        assert_eq!(skill.os, vec!["darwin", "linux"]);
        assert_eq!(skill.bins, vec!["curl"]);
        assert_eq!(skill.env, vec!["WTTR_CITY"]);
        assert_eq!(skill.outside_steps.len(), 1);
        assert!(!skill_fits(&skill, "windows", |_| true, |_| true), "not for windows");
        assert!(skill_fits(&skill, "linux", |b| b == "curl", |e| e == "WTTR_CITY"));
        assert!(!skill_fits(&skill, "linux", |_| false, |_| true), "curl missing");
    }

    #[test]
    fn a_question_about_a_thing_is_left_to_the_chat() {
        assert!(is_a_question_about_it("how do i play music on spotify?"));
        assert!(is_a_question_about_it("que cancion es esta"));
        assert!(!is_a_question_about_it("pon algo de bad bunny en spotify"));
        assert!(!is_a_question_about_it("play blinding lights"));
    }

    #[test]
    fn a_long_message_that_only_mentions_music_never_asks_the_engine() {
        assert!(maybe_asks("got an internship at a company called Spotify!! starts in june, how should i prepare for the first week").is_empty());
        assert!(maybe_asks("theres a song named after his dog and i swear its the saddest thing, help me write him a card").is_empty());
        assert!(!maybe_asks("i wanna hear some drake rn").is_empty(), "a short hint still asks");
        assert!(!maybe_asks("mute pls my mum is coming").is_empty());
    }

    #[test]
    fn the_one_skill_that_fits_or_none() {
        let skill = |name: &str, description: &str| Skill { name: name.into(), description: description.into(), ..Default::default() };
        let skills = vec![skill("weather-brief", "Morning weather brief for a city"), skill("pdf-merge", "Merge several PDF files into one document"), skill("git-summary", "Summarise recent commits in a git repository")];
        assert_eq!(pick_skill("merge these pdf files into one", &skills).map(|s| s.name.as_str()), Some("pdf-merge"));
        assert_eq!(pick_skill("what's the weather brief for madrid this morning", &skills).map(|s| s.name.as_str()), Some("weather-brief"));
        assert_eq!(pick_skill("tell me a joke", &skills), None);
        assert_eq!(pick_skill("one more thing", &skills), None, "a shared short word is not enough");
    }
}

#[cfg(test)]
mod p_m183_tests {
    #[test]
    fn a_short_message_takes_the_chats_language() {
        super::set_reply_lang_in_chat("vale i en alemany tb?", "m'ho pots posar en francès que ho he de presentar a l'intercanvi?");
        assert_eq!(super::say("en", "es", "ca"), "ca");
        super::set_reply_lang_in_chat("vale, y en aleman?", "¿me lo puedes poner en francés que lo tengo que presentar?");
        assert_eq!(super::say("en", "es", "ca"), "es");
        // A clear Spanish message in a Catalan chat stays Spanish.
        super::set_reply_lang_in_chat("quiero los nombres en alemán, por favor", "fes-me un dibuix del cor");
        assert_eq!(super::say("en", "es", "ca"), "es");
    }
}
