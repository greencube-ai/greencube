//! Bookings: Cal.com (API key) and Calendly (personal access token). Both only read here: the
//! next bookings and the person's booking links. The key stays on this PC, sealed with the
//! other secrets; requests go straight to Cal.com / Calendly.
//!
//! API details checked against the official docs on 18 Nov 2026: Calendly v2 at
//! api.calendly.com (users/me, scheduled_events with min_start_time + sort, event_types);
//! Cal.com v2 (GET /v2/bookings with `cal-api-version: 2026-05-01`, /v2/me, GET /v2/event-types
//! with `cal-api-version: 2026-06-12`, `bookingUrl` per type). Cal.com's host is not stated in
//! the reference pages: api.cal.com, to confirm with a real key.

use crate::agent_core::{ActionSpec, Asks, Connector, Risk};
use serde_json::{json, Value};
use std::sync::Mutex;

/// Set when the person connects either service (and at start-up from the saved settings).
pub static CAL_COM_KEY: Mutex<Option<String>> = Mutex::new(None);
pub static CALENDLY_TOKEN: Mutex<Option<String>> = Mutex::new(None);

const CAL_COM: &str = "https://api.cal.com/v2";
const CALENDLY: &str = "https://api.calendly.com";

pub struct Bookings;

fn list(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn key(of: &Mutex<Option<String>>) -> Option<String> {
    of.lock().ok().and_then(|k| k.clone()).filter(|k| !k.trim().is_empty())
}

impl Connector for Bookings {
    fn id(&self) -> &str {
        "bookings"
    }
    fn name(&self) -> &str {
        "Cal.com & Calendly"
    }
    fn connected(&self) -> bool {
        key(&CAL_COM_KEY).is_some() || key(&CALENDLY_TOKEN).is_some()
    }
    fn actions(&self) -> Vec<ActionSpec> {
        let things = list(&["booking", "bookings", "booked", "reserva", "reservas", "reservado", "calendly", "cal com", "appointments", "citas", "meetings", "reunions", "reuniones"]);
        vec![
            ActionSpec {
                id: "bookings.upcoming".into(),
                connector: "bookings".into(),
                title: "My next bookings".into(),
                asks: Asks {
                    verbs: list(&["who", "what", "show", "list", "any", "check", "quien", "que", "mira", "ensename", "tengo", "have", "qui"]),
                    things: things.clone(),
                    alone: list(&["who booked me", "quien me ha reservado", "my bookings", "mis reservas", "my calendly", "my cal com"]),
                    // "Sum up the whole Granada thread with Marcos: what's booked, what I owe" listed Cal.com
                    // (set g, m40c, 25 Nov): an email thread and a trip are not the booking calendars.
                    not_with: list(&["link", "enlace", "enllac", "how do i", "como se", "what is calendly", "que es calendly", "thread", "hilo", "email", "e mail", "correo", "correu",
                        "hostal", "hostel", "hotel", "flight", "vuelo", "vol ", "bus", "tren", "train", "alhambra", "entradas", "tickets",
                        // A question about booking in general is no look at theirs: "¿Cómo evitan las webs de
                        // reservas que dos personas reserven la misma hora?" listed their bookings (set e, m43).
                        "como evitan", "como funciona", "como funcionan", "com funciona", "com funcionen", "how does", "how do booking", "how do sites", "how do websites",
                        "webs de", "websites", "web sites", "booking sites", "booking systems", "sistemas de reserva", "in general", "en general", "por que ", "why do "]),
                    ..Default::default()
                },
                fields: vec![],
                risk: Risk::Read,
            },
            ActionSpec {
                id: "bookings.link".into(),
                connector: "bookings".into(),
                title: "My booking link".into(),
                asks: Asks {
                    verbs: list(&["link", "enlace", "enllac", "url"]),
                    things: list(&["booking", "book", "reservar", "reserva", "calendly", "cal com", "schedule", "agenda", "meeting", "reunion"]),
                    alone: list(&["my booking link", "my calendly link", "mi enlace de reservas", "mi calendly"]),
                    ..Default::default()
                },
                fields: vec![],
                risk: Risk::Read,
            },
        ]
    }
    fn fill_in_code(&self, action: &str, _message: &str) -> Option<Value> {
        matches!(action, "bookings.upcoming" | "bookings.link").then(|| json!({}))
    }
    fn run(&self, action: &str, _form: &Value) -> Result<String, String> {
        let mut lines = Vec::new();
        let mut errors = Vec::new();
        if let Some(k) = key(&CAL_COM_KEY) {
            match if action == "bookings.link" { cal_com_links(&k) } else { cal_com_upcoming(&k) } {
                Ok(found) => lines.extend(found.into_iter().map(|l| format!("{l} (Cal.com)"))),
                Err(e) => errors.push(format!("Cal.com: {e}")),
            }
        }
        if let Some(t) = key(&CALENDLY_TOKEN) {
            match if action == "bookings.link" { calendly_links(&t) } else { calendly_upcoming(&t) } {
                Ok(found) => lines.extend(found.into_iter().map(|l| format!("{l} (Calendly)"))),
                Err(e) => errors.push(format!("Calendly: {e}")),
            }
        }
        if lines.is_empty() && !errors.is_empty() {
            return Err(errors.join("; "));
        }
        let head = if action == "bookings.link" {
            crate::agent_core::say("Your booking links:", "Tus enlaces para reservar:", "Els teus enllaços per reservar:")
        } else if lines.is_empty() {
            crate::agent_core::say("No upcoming bookings.", "No tienes reservas próximas.", "No tens reserves properes.")
        } else {
            crate::agent_core::say("Your next bookings:", "Tus próximas reservas:", "Les teves properes reserves:")
        };
        let mut out = head;
        for line in &lines {
            out.push_str("\n- ");
            out.push_str(line);
        }
        for e in errors {
            out.push_str(&format!("\n({e})"));
        }
        Ok(out)
    }
}

/// "que tengo esta semana", "tengo algo mañana?", "am i free on thursday", "tinc res dimecres?": a
/// question about the person's own time, with no booking word. All of these got "I have no access
/// to your calendar" with Cal.com and Calendly connected (fresh set, m32 and m33, 23 Nov).
/// Some(Some(day)) for one day, Some(None) for the week; None when it is not that. Every other word
/// must be one of the asking words, so "tengo examen mañana, ayúdame" is not it.
pub fn schedule_asked(message: &str, today: time::Date) -> Option<Option<time::Date>> {
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    if words.is_empty() || words.len() > 12 || crate::app_howto::in_general(message) {
        return None;
    }
    const ASK: &[&str] = &[
        "tengo", "tinc", "have", "got", "do", "does", "am", "is", "are", "what", "whats", "que", "qu", "algo", "res", "anything", "something", "nothing", "plans", "plan", "planes",
        "free", "libre", "lliure", "busy", "ocupado", "ocupada", "ocupat", "schedule", "agenda", "calendario", "calendar", "calendari", "on", "my", "mi", "meu", "meva", "for",
        "this", "esta", "este", "aquesta", "aquest", "the", "el", "la", "a", "at", "o", "or", "y", "and", "i", "me", "estoy", "estic", "s", "hay", "there", "any", "some",
        "pendiente", "pending", "booked", "reservado", "apuntado", "coming", "up", "upcoming", "next", "proximo", "proxims", "dias", "days", "pasa", "happening", "cosa",
        "alguna", "algun", "hi", "ha", "tienes", "we", "us", "nos", "tenemos", "check", "mira", "mirame", "dime", "tell", "show", "please", "pls", "porfa",
        "q", "k", "alguien", "algu", "anyone", "someone", "somebody", "apuntado", "apuntada", "apuntat", "reservado", "quedado", "nadie", "ningu", "ningun",
        // "any meetings today?" listed Wednesday's bookings as today's (fresh set c, m35, 23 Nov).
        "meeting", "meetings", "reunion", "reuniones", "reunio", "reunions", "cita", "citas", "booking", "bookings", "reserva", "reservas", "reserves", "call", "calls",
        "appointment", "appointments", "llamada", "llamadas", "events", "eventos", "que", "qu", "tinc", "with", "con",
        // "Quines reserves tinc a Cal.com aquesta setmana?", "do I have algo el jueves 26?" (fresh set c, m35).
        "quines", "quins", "reserves", "cal", "com", "calendly", "in", "at", "de", "del", "dia", "day",
        // "Quantes reserves tinc aquesta setmana?", "What did I have booked yesterday?", "tengo una reserva
        // el jueves, no?" went to the engine, which said "no access" or listed the wrong day (fresh set d, m36).
        "quantes", "quants", "cuantas", "cuantos", "how", "many", "did", "had", "tuve", "tenia", "vaig", "una", "un", "an", "no", "verdad", "right", "oi", "cierto",
        // "Quina és la meva propera cita al Calendly?" read the dentist email (fresh set f, m39, 24 Nov).
        "quina", "quin", "es", "al", "propera", "proper", "properes", "propers", "proxima", "proximas", "seguent", "siguiente", "meva", "mis", "my",
        "que", "viene", "ve", "vinent", "after", "semana", "setmana", "week", "hora", "para", "for",
    ];
    const WEEK: &[&str] = &["week", "semana", "setmana"];
    const DAYS: &[(&[&str], u8)] = &[
        (&["monday", "lunes", "dilluns"], 0), (&["tuesday", "martes", "dimarts"], 1), (&["wednesday", "miercoles", "dimecres"], 2), (&["thursday", "jueves", "dijous"], 3),
        (&["friday", "viernes", "divendres"], 4), (&["saturday", "sabado", "dissabte"], 5), (&["sunday", "domingo", "diumenge"], 6),
    ];
    let mut day: Option<time::Date> = None;
    let mut week = false;
    let mut asked = false;
    for w in &words {
        if ["propera", "proper", "properes", "propers", "proxima", "proximo", "next", "siguiente", "seguent", "upcoming"].contains(w) && !next_week_asked(message) {
            // "la meva propera cita", "my next booking": the list of what is coming.
            week = true;
        }
        if next_week_asked(message) && (WEEK.contains(w) || *w == "next") {
            let from = today.weekday().number_days_from_monday() as i64;
            day = today.checked_add(time::Duration::days(7 - from));
            asked = true;
        } else if ["finde", "weekend", "findes"].contains(w) || (*w == "semana" && plain.contains("fin de semana")) || (*w == "setmana" && plain.contains("cap de setmana")) {
            // "tengo plan el finde?" listed Wednesday's bookings as the weekend's (fresh set e, m37):
            // the coming Saturday; the caller adds Sunday (see `weekend_asked`).
            let from = today.weekday().number_days_from_monday() as i64;
            day = today.checked_add(time::Duration::days(if from == 6 { 0 } else { 5 - from }));
            asked = true;
        } else if ["tomorrow", "manana", "dema"].contains(w) {
            day = today.next_day();
        } else if ["yesterday", "ayer", "ahir"].contains(w) {
            day = today.previous_day();
        } else if ["pasada", "passada", "past", "last", "anterior", "tuve", "vaig"].contains(w) && words.iter().any(|x| WEEK.contains(x)) {
            // "¿Qué reservas tuve la semana pasada?" listed the coming ones (fresh set e, m37).
            day = today.checked_sub(time::Duration::days(7));
            asked = true;
        } else if ["today", "hoy", "avui", "tonight", "esta noche", "aquesta nit"].contains(w) {
            day = Some(today);
        } else if WEEK.contains(w) {
            week = true;
        } else if let Some((_, n)) = DAYS.iter().find(|(names, _)| names.contains(w)) {
            let from = today.weekday().number_days_from_monday();
            let ahead = (*n as i64 - from as i64).rem_euclid(7);
            day = today.checked_add(time::Duration::days(ahead));
        } else if w.chars().all(|c| c.is_ascii_digit()) && w.len() <= 2 {
            // "el jueves 26": the date with its day name.
            if let Ok(n) = w.parse::<u8>() {
                if day.is_none() {
                    day = today.replace_day(n).ok();
                }
            }
        } else if ASK.contains(w) {
            if ["tengo", "tinc", "have", "got", "had", "tuve", "tenia", "booked", "free", "libre", "lliure", "busy", "ocupado", "ocupada", "ocupat", "schedule", "agenda", "calendario", "calendar", "calendari", "plans", "planes", "algo", "anything", "res", "hay", "pendiente", "tienes", "tenemos", "apuntado", "apuntada", "apuntat", "alguien", "anyone", "someone", "meeting", "meetings", "reunion", "reuniones", "cita", "citas", "booking", "bookings", "reserva", "reservas", "call", "calls", "appointment", "appointments", "reserves", "calendly"].contains(w) {
                asked = true;
            }
        } else if words.iter().any(|x| ["reserva", "reservas", "reserves", "booking", "bookings", "cita", "citas", "reunion", "meeting"].contains(x)) && words.len() <= 12 {
            // A booking named with a day, in other words around it: "¿Le consta mi reserva con el doctor
            // Puig para el jueves?" searched the email instead (fresh set e, m37, 24 Nov).
            continue;
        } else {
            return None;
        }
    }
    if !asked || (day.is_none() && !week) {
        return None;
    }
    Some(day)
}

/// An answer that is the app's list of bookings.
pub fn is_bookings_list(answer: &str) -> bool {
    const HEADS: &[&str] = &["Your next bookings:", "Tus próximas reservas:", "Les teves properes reserves:", "Booked on ", "Reservado el ", "Reservat el "];
    HEADS.iter().any(|h| answer.trim_start().starts_with(h))
}

/// "and the one after that?" under the bookings just listed: the next line of that list, or that there
/// is none. The engine invented "November 26th at 11:30" (fresh set e, Qwen, 24 Nov).
pub fn after_listed(message: &str, last_answer: &str) -> Option<String> {
    if !is_bookings_list(last_answer) {
        return None;
    }
    let plain = format!(" {} ", crate::routing::normalize(message));
    if plain.split_whitespace().count() > 9 {
        return None;
    }
    const AFTER: &[&str] = &[
        " after that", " one after", " the next one", " and after", " then after", " the second", " second one", " the other one", " y despues", " y la siguiente", " la siguiente",
        " y la otra", " la otra", " la segunda", " y luego", " i despres", " la seguent", " l altra", " la segona", " y el siguiente", " el siguiente", " el segundo",
    ];
    if !AFTER.iter().any(|w| plain.contains(w)) {
        return None;
    }
    let lines: Vec<&str> = last_answer.lines().filter_map(|l| l.trim().strip_prefix("- ")).collect();
    Some(match lines.get(1) {
        Some(second) if lines.len() == 2 => crate::agent_core::say(
            &format!("After that: {second}. Nothing else is coming up in Cal.com or Calendly."),
            &format!("Después: {second}. No hay nada más próximo en Cal.com ni en Calendly."),
            &format!("Després: {second}. No hi ha res més proper a Cal.com ni a Calendly."),
        ),
        Some(second) => crate::agent_core::say(&format!("After that: {second}."), &format!("Después: {second}."), &format!("Després: {second}.")),
        None => crate::agent_core::say(
            "That's the only upcoming booking I see in Cal.com and Calendly.",
            "Es la única reserva próxima que veo en Cal.com y Calendly.",
            "És l'única reserva propera que veig a Cal.com i Calendly.",
        ),
    })
}

/// "next week", "la semana que viene", "la setmana que ve": Monday to Sunday of next week.
pub fn next_week_asked(message: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(message));
    [" next week", " semana que viene", " proxima semana", " semana proxima", " setmana que ve", " propera setmana", " setmana vinent", " semana siguiente"].iter().any(|w| plain.contains(w))
}

/// "el finde", "this weekend", "cap de setmana": Saturday and Sunday, not one day.
pub fn weekend_asked(message: &str) -> bool {
    let plain = format!(" {} ", crate::routing::normalize(message));
    [" finde ", " findes ", " weekend ", " fin de semana ", " cap de setmana "].iter().any(|w| plain.contains(w))
}

/// The bookings on one day, from the list `run` gives ("- 25 Nov 11:30: ..."), and the day as the
/// lines write it ("26 Nov").
pub fn on_day(listed: &str, day: time::Date) -> (Vec<String>, String) {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let label = format!("{} {}", day.day(), MONTHS[day.month() as usize - 1]);
    let lines = listed.lines().filter_map(|l| l.strip_prefix("- ")).filter(|l| l.starts_with(&format!("{label} "))).map(str::to_string).collect();
    (lines, label)
}

fn get(url: &str, token: &str, version: Option<&str>) -> Result<Value, String> {
    let client = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let mut request = client.get(url).bearer_auth(token);
    if let Some(v) = version {
        request = request.header("cal-api-version", v);
    }
    let response = request.send().map_err(|_| "could not be reached".to_string())?;
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err("the key was refused: connect it again".into());
    }
    if !status.is_success() {
        return Err(format!("answered {}", status.as_u16()));
    }
    serde_json::from_str(&response.text().map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// "2026-11-21T10:00:00.000Z" as "21 Nov 11:00", in this computer's own time zone. It said
/// "10:30 UTC" for a booking at 11:30 in Madrid (devil set, m32, 22 Nov).
pub fn when(iso: &str) -> String {
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    when_in(iso, offset)
}

/// `when`, in the given time zone.
pub fn when_in(iso: &str, offset: time::UtcOffset) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let num = |range: std::ops::Range<usize>| iso.get(range).and_then(|t| t.parse::<u32>().ok());
    let parsed = (|| {
        let month = time::Month::try_from(num(5..7)? as u8).ok()?;
        let date = time::Date::from_calendar_date(num(0..4)? as i32, month, num(8..10)? as u8).ok()?;
        let clock = time::Time::from_hms(num(11..13)? as u8, num(14..16)? as u8, 0).ok()?;
        // A time written with its own offset ("+01:00") is moved by it; "Z" or none is UTC.
        let written = iso.get(19..).and_then(|rest| {
            let rest = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
            let sign = match rest.chars().next()? {
                '+' => 1,
                '-' => -1,
                _ => return None,
            };
            let h = rest.get(1..3)?.parse::<i8>().ok()?;
            let m = rest.get(4..6)?.parse::<i8>().ok()?;
            time::UtcOffset::from_hms(sign * h, sign * m, 0).ok()
        });
        Some(time::PrimitiveDateTime::new(date, clock).assume_offset(written.unwrap_or(time::UtcOffset::UTC)).to_offset(offset))
    })();
    match parsed {
        Some(at) => format!("{} {} {:02}:{:02}", at.day(), MONTHS[at.month() as usize - 1], at.hour(), at.minute()),
        None => iso.to_string(),
    }
}

pub fn cal_com_booking_lines(value: &Value) -> Vec<String> {
    value["data"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|b| b["status"].as_str() != Some("cancelled") && b["status"].as_str() != Some("rejected"))
                .take(10)
                .map(|b| {
                    let who: Vec<&str> = b["attendees"].as_array().map(|a| a.iter().filter_map(|p| p["name"].as_str()).collect()).unwrap_or_default();
                    let with = if who.is_empty() { String::new() } else { format!(" with {}", who.join(", ")) };
                    format!("{}: {}{}", when(b["start"].as_str().unwrap_or("")), b["title"].as_str().unwrap_or("Booking"), with)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn cal_com_upcoming(k: &str) -> Result<Vec<String>, String> {
    let value = get(&format!("{CAL_COM}/bookings?status=upcoming&limit=10"), k, Some("2026-05-01"))?;
    let mut lines = cal_com_booking_lines(&value);
    lines.sort();
    Ok(lines)
}

fn cal_com_links(k: &str) -> Result<Vec<String>, String> {
    let me = get(&format!("{CAL_COM}/me"), k, None)?;
    let username = me["data"]["username"].as_str().ok_or("no username on the account")?;
    let types = get(&format!("{CAL_COM}/event-types?username={username}"), k, Some("2026-06-12"))?;
    Ok(types["data"]
        .as_array()
        .map(|t| t.iter().filter(|e| e["hidden"].as_bool() != Some(true)).filter_map(|e| Some(format!("{} ({} min): {}", e["title"].as_str()?, e["lengthInMinutes"].as_u64().unwrap_or(0), e["bookingUrl"].as_str()?))).collect())
        .unwrap_or_default())
}

pub fn calendly_event_lines(value: &Value) -> Vec<String> {
    value["collection"]
        .as_array()
        .map(|items| items.iter().filter(|e| e["status"].as_str() != Some("canceled")).take(10).map(|e| format!("{}: {}", when(e["start_time"].as_str().unwrap_or("")), e["name"].as_str().unwrap_or("Meeting"))).collect())
        .unwrap_or_default()
}

fn calendly_me(t: &str) -> Result<Value, String> {
    match get(&format!("{CALENDLY}/users/me"), t, None) {
        Ok(me) => Ok(me["resource"].clone()),
        // A personal access token made with Calendly's default choices has no `users:read`: "who
        // am I" is refused (403) while the bookings can be read. The token says whose it is
        // (test account, 22 Nov): the account from it.
        Err(error) => calendly_user_in_token(t).map(|uri| serde_json::json!({ "uri": uri })).ok_or(error),
    }
}

/// The account a Calendly personal access token belongs to, from the token itself (its payload's
/// `user_uuid`), as Calendly's user URI.
fn calendly_user_in_token(t: &str) -> Option<String> {
    use base64::Engine;
    let payload = t.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    let uuid = claims["user_uuid"].as_str()?;
    (!uuid.is_empty() && uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-')).then(|| format!("{CALENDLY}/users/{uuid}"))
}

fn calendly_upcoming(t: &str) -> Result<Vec<String>, String> {
    let me = calendly_me(t)?;
    let user = me["uri"].as_str().ok_or("no user")?;
    let now = crate::commands::now_rfc3339_utc_for_connectors();
    let url = reqwest::Url::parse_with_params(&format!("{CALENDLY}/scheduled_events"), &[("user", user), ("min_start_time", now.as_str()), ("status", "active"), ("sort", "start_time:asc"), ("count", "10")]).map_err(|e| e.to_string())?;
    Ok(calendly_event_lines(&get(url.as_str(), t, None)?))
}

fn calendly_links(t: &str) -> Result<Vec<String>, String> {
    let me = calendly_me(t)?;
    let user = me["uri"].as_str().ok_or("no user")?;
    let url = reqwest::Url::parse_with_params(&format!("{CALENDLY}/event_types"), &[("user", user), ("active", "true")]).map_err(|e| e.to_string())?;
    let types = get(url.as_str(), t, None)?;
    let mut lines: Vec<String> = types["collection"]
        .as_array()
        .map(|c| c.iter().filter_map(|e| Some(format!("{} ({} min): {}", e["name"].as_str()?, e["duration"].as_u64().unwrap_or(0), e["scheduling_url"].as_str()?))).collect())
        .unwrap_or_default();
    if let Some(all) = me["scheduling_url"].as_str() {
        lines.insert(0, format!("All your event types: {all}"));
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_core::pick_actions;

    #[test]
    fn a_calendly_token_says_whose_it_is() {
        // header.payload.signature, the payload {"user_uuid":"0a1b2c3d-1111-2222-3333-444455556666"}
        let payload = "eyJ1c2VyX3V1aWQiOiIwYTFiMmMzZC0xMTExLTIyMjItMzMzMy00NDQ0NTU1NTY2NjYifQ";
        let token = format!("eyJhbGciOiJFUzI1NiJ9.{payload}.c2ln");
        assert_eq!(calendly_user_in_token(&token).as_deref(), Some("https://api.calendly.com/users/0a1b2c3d-1111-2222-3333-444455556666"));
        assert_eq!(calendly_user_in_token("not-a-token"), None);
    }

    #[test]
    fn booking_asks_pick_the_right_action() {
        let actions = Bookings.actions();
        let first = |m: &str| pick_actions(m, &actions, 1).first().map(|a| a.id.clone());
        assert_eq!(first("who booked me this week").as_deref(), Some("bookings.upcoming"));
        assert_ne!(first("Sum up the whole Granada thread with Marcos: what's booked, what I owe, what I still have to do.").as_deref(), Some("bookings.upcoming"));
        assert_eq!(first("tengo reservas en calendly?").as_deref(), Some("bookings.upcoming"));
        assert_eq!(first("send me my calendly link").as_deref(), Some("bookings.link"));
        assert_eq!(first("what is calendly"), None, "a question about it");
        assert_ne!(first("¿Cómo evitan las webs de reservas que dos personas reserven la misma hora?").as_deref(), Some("bookings.upcoming"), "booking in general");
        assert_ne!(first("How do booking sites stop two people booking the same slot?").as_deref(), Some("bookings.upcoming"), "booking in general");
        assert_eq!(first("book a table for two"), None);
    }

    #[test]
    fn a_question_about_their_own_time() {
        let monday = time::Date::from_calendar_date(2026, time::Month::November, 23).unwrap();
        let thursday = time::Date::from_calendar_date(2026, time::Month::November, 26).unwrap();
        assert_eq!(super::schedule_asked("que tengo esta semana", monday), Some(None));
        assert_eq!(super::schedule_asked("tengo algo mañana?", monday), monday.next_day().map(Some));
        assert_eq!(super::schedule_asked("tengo algo el jueves o estoy free?", monday), Some(Some(thursday)));
        assert_eq!(super::schedule_asked("Quantes reserves tinc aquesta setmana?", monday), Some(None));
        assert_eq!(super::schedule_asked("What did I have booked yesterday?", monday), Some(monday.previous_day()));
        assert_eq!(super::schedule_asked("tengo una reserva el jueves, no?", monday), Some(Some(thursday)));
        assert_eq!(super::schedule_asked("how many days until christmas?", monday), None);
        assert_eq!(super::schedule_asked("am i free on thursday", monday), Some(Some(thursday)));
        assert_eq!(super::schedule_asked("¿tengo a alguien apuntado hoy?", monday), Some(Some(monday)));
        assert!(super::schedule_asked("q tengo el miércoles", monday).is_some());
        assert_eq!(super::schedule_asked("any meetings today?", monday), Some(Some(monday)));
        assert_eq!(super::schedule_asked("Quines reserves tinc a Cal.com aquesta setmana?", monday), Some(None));
        assert_eq!(super::schedule_asked("do I have algo el jueves 26?", monday), Some(Some(thursday)));
        assert_eq!(super::schedule_asked("¿Qué citas tengo hoy?", monday), Some(Some(monday)));
        // Lookalikes: something else to do that day.
        assert_eq!(super::schedule_asked("tengo examen mañana ayudame a estudiar", monday), None);
        assert_eq!(super::schedule_asked("what is the weather tomorrow", monday), None);
        assert_eq!(super::schedule_asked("tomorrow", monday), None);
        // "tengo plan el finde?": the coming Saturday (the caller adds Sunday).
        assert_eq!(super::schedule_asked("tengo plan el finde?", monday), Some(monday.checked_add(time::Duration::days(5))));
        assert!(super::weekend_asked("tengo plan el finde?") && super::weekend_asked("anything this weekend?") && !super::weekend_asked("this week"));
        let listed = "Your next bookings:\n- 25 Nov 11:30: Call (Cal.com)\n- 25 Nov 15:00: Meeting (Calendly)";
        assert!(super::after_listed("and the one after that?", listed).unwrap().contains("25 Nov 15:00"));
        assert!(super::after_listed("and the one after that?", "Here is your quiz").is_none());
        assert!(super::after_listed("tell me a long story about bookings please and more words here", listed).is_none());
        assert_eq!(super::schedule_asked("¿Cómo evitan las webs de reservas que dos personas reserven la misma hora?", monday), None);
        assert_eq!(super::schedule_asked("¿Me ha reservado alguien hora para la semana que viene?", monday), Some(monday.checked_add(time::Duration::days(7))));
        assert!(super::schedule_asked("Quina és la meva propera cita al Calendly?", monday).is_some());
        let (lines, label) = super::on_day("Your next bookings:\n- 25 Nov 11:30: Call (Cal.com)\n- 26 Nov 09:00: Demo (Calendly)", thursday);
        assert_eq!((lines.len(), label.as_str()), (1, "26 Nov"));
    }

    #[test]
    fn replies_are_read_from_each_service() {
        let cal = json!({"data": [{"title": "Intro call", "start": "2026-11-21T10:00:00.000Z", "status": "accepted", "attendees": [{"name": "Ana"}]}, {"title": "x", "start": "2026-11-22T10:00:00.000Z", "status": "cancelled"}]});
        assert!(cal_com_booking_lines(&cal)[0].ends_with(": Intro call with Ana"));
        let madrid = time::UtcOffset::from_hms(1, 0, 0).unwrap();
        assert_eq!(when_in("2026-11-23T10:30:00.000Z", madrid), "23 Nov 11:30");
        assert_eq!(when_in("2026-11-23T23:30:00Z", madrid), "24 Nov 00:30");
        assert_eq!(when_in("2026-11-24T16:30:00-05:00", time::UtcOffset::UTC), "24 Nov 21:30");
        let calendly = json!({"collection": [{"name": "30 Minute Meeting", "start_time": "2026-11-24T16:30:00.000000Z", "status": "active"}]});
        assert!(calendly_event_lines(&calendly)[0].ends_with(": 30 Minute Meeting"));
    }
}
