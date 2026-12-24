//! Minimal CalDAV client, shaped specifically against iCloud Calendar and
//! Reminders. Not a general CalDAV library: writes are limited to creating a
//! brand-new VEVENT/VTODO (no edit, no delete, no recurrence — RRULE is
//! ignored on read, since a recurring event's individual instances in the
//! requested window still come back from the server's own calendar-query
//! expansion, which is enough for a "what's coming up" read), no VJOURNAL.
//! Good enough for a messaging agent's "read my calendar/reminders" context
//! and simple "add this" writes, not a calendar sync engine.
//!
//! iCloud has no OAuth for calendar data — the standard third-party access
//! method (used by every non-Apple CalDAV client: Thunderbird, DAVx5, etc.)
//! is HTTP Basic Auth with an app-specific password generated at
//! appleid.apple.com, against the discovery flow implemented here.
//!
//! Reminders share this file rather than living in a separate module because
//! iCloud exposes reminder lists as ordinary calendar collections in the
//! same `calendar-home-set` — the only difference from an event calendar is
//! which component type (`VEVENT` vs `VTODO`) a `calendar-query` REPORT asks
//! for, so `fetch_reminders` reuses the exact same discovery step as
//! `fetch_upcoming_events`.

use reqwest::Method;

use crate::dav;

const ICLOUD_CALDAV_ROOT: &str = "https://caldav.icloud.com/";

pub struct CalendarEvent {
    pub calendar_name: String,
    pub summary: String,
    pub start: String,
    pub end: String,
    pub all_day: bool,
}

pub struct ReminderItem {
    pub list_name: String,
    pub title: String,
    pub due: Option<String>,
}

// ---------------------------------------------------------------------------
// iCalendar (RFC 5545) — just enough VEVENT/VTODO field extraction for a
// summary view. No RRULE/EXDATE handling, no VALARM, no attendee parsing.
// ---------------------------------------------------------------------------

/// iCloud's own compact form (`20260721T090000Z`) is what CalDAV's
/// time-range filter expects; this app's calendar UI elsewhere works with
/// RFC3339. Convert only as far as the display needs — this is not a full
/// datetime library, just enough to show "when" in a context blurb.
fn format_ics_datetime(value: &str, date_only: bool) -> String {
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    if date_only {
        return if digits.len() >= 8 {
            format!("{}-{}-{}", &digits[0..4], &digits[4..6], &digits[6..8])
        } else {
            value.to_string()
        };
    }
    if digits.len() >= 14 {
        let suffix = if value.ends_with('Z') { "Z" } else { "" };
        format!(
            "{}-{}-{}T{}:{}:{}{}",
            &digits[0..4],
            &digits[4..6],
            &digits[6..8],
            &digits[8..10],
            &digits[10..12],
            &digits[12..14],
            suffix
        )
    } else if digits.len() >= 8 {
        format!("{}-{}-{}", &digits[0..4], &digits[4..6], &digits[6..8])
    } else {
        value.to_string()
    }
}

struct ParsedVevent {
    summary: String,
    start: String,
    end: String,
    all_day: bool,
}

fn parse_vevents(ics: &str) -> Vec<ParsedVevent> {
    let lines = dav::unfold_lines(ics);
    let mut events = Vec::new();
    let mut in_event = false;
    let mut summary = String::new();
    let mut dtstart = String::new();
    let mut dtend = String::new();
    let mut all_day = false;

    for line in &lines {
        if line.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_event = true;
            summary.clear();
            dtstart.clear();
            dtend.clear();
            all_day = false;
            continue;
        }
        if line.eq_ignore_ascii_case("END:VEVENT") {
            if in_event && !dtstart.is_empty() {
                events.push(ParsedVevent {
                    summary: if summary.is_empty() {
                        "(untitled event)".to_string()
                    } else {
                        summary.clone()
                    },
                    start: dtstart.clone(),
                    end: if dtend.is_empty() {
                        dtstart.clone()
                    } else {
                        dtend.clone()
                    },
                    all_day,
                });
            }
            in_event = false;
            continue;
        }
        if !in_event {
            continue;
        }

        let Some(colon_idx) = line.find(':') else {
            continue;
        };
        let (key_part, value) = line.split_at(colon_idx);
        let value = &value[1..];
        let key_upper = key_part.to_ascii_uppercase();
        let key = key_upper.split(';').next().unwrap_or("");
        let date_only = key_upper.contains("VALUE=DATE") && !key_upper.contains("VALUE=DATE-TIME");

        match key {
            "SUMMARY" => summary = dav::unescape_text(value),
            "DTSTART" => {
                dtstart = format_ics_datetime(value, date_only);
                if date_only {
                    all_day = true;
                }
            }
            "DTEND" => dtend = format_ics_datetime(value, date_only),
            _ => {}
        }
    }
    events
}

struct ParsedVtodo {
    summary: String,
    due: Option<String>,
    completed: bool,
}

fn parse_vtodos(ics: &str) -> Vec<ParsedVtodo> {
    let lines = dav::unfold_lines(ics);
    let mut todos = Vec::new();
    let mut in_todo = false;
    let mut summary = String::new();
    let mut due = String::new();
    let mut status = String::new();

    for line in &lines {
        if line.eq_ignore_ascii_case("BEGIN:VTODO") {
            in_todo = true;
            summary.clear();
            due.clear();
            status.clear();
            continue;
        }
        if line.eq_ignore_ascii_case("END:VTODO") {
            if in_todo {
                todos.push(ParsedVtodo {
                    summary: if summary.is_empty() {
                        "(untitled reminder)".to_string()
                    } else {
                        summary.clone()
                    },
                    due: if due.is_empty() {
                        None
                    } else {
                        Some(due.clone())
                    },
                    completed: status.eq_ignore_ascii_case("COMPLETED"),
                });
            }
            in_todo = false;
            continue;
        }
        if !in_todo {
            continue;
        }

        let Some(colon_idx) = line.find(':') else {
            continue;
        };
        let (key_part, value) = line.split_at(colon_idx);
        let value = &value[1..];
        let key_upper = key_part.to_ascii_uppercase();
        let key = key_upper.split(';').next().unwrap_or("");
        let date_only = key_upper.contains("VALUE=DATE") && !key_upper.contains("VALUE=DATE-TIME");

        match key {
            "SUMMARY" => summary = dav::unescape_text(value),
            "DUE" => due = format_ics_datetime(value, date_only),
            "STATUS" => status = value.trim().to_string(),
            _ => {}
        }
    }
    todos
}

// ---------------------------------------------------------------------------
// Discovery — shared between events and reminders, since both live in the
// same calendar-home-set.
// ---------------------------------------------------------------------------

const HOME_SET_PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<A:propfind xmlns:A="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <A:prop>
    <C:calendar-home-set/>
  </A:prop>
</A:propfind>"#;

const CALENDAR_LIST_PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<A:propfind xmlns:A="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <A:prop>
    <A:resourcetype/>
    <A:displayname/>
  </A:prop>
</A:propfind>"#;

/// Confirms an Apple ID + app-specific password actually authenticate,
/// without fetching any calendar data. Used by the "connect" step so a typo'd
/// password is caught immediately instead of surfacing later as an agent
/// silently missing calendar context.
pub fn validate_credentials(apple_id: &str, app_password: &str) -> Result<(), String> {
    let client = dav::dav_client()?;
    dav::discover_principal_url(&client, ICLOUD_CALDAV_ROOT, apple_id, app_password)?;
    Ok(())
}

/// Also covers reminder lists: iCloud stores both under the same calendar-home-set.
const CALENDARS: dav::Home = dav::Home {
    root: ICLOUD_CALDAV_ROOT,
    home_query: HOME_SET_PROPFIND_BODY,
    home_tag: b"calendar-home-set",
    list_query: CALENDAR_LIST_PROPFIND_BODY,
    resourcetype: b"calendar",
    no_home: "Could not find your iCloud calendar list.",
    no_collections: "No calendars were found in your iCloud account.",
};

fn compact_utc_rfc3339(value: &str) -> Result<String, String> {
    let value = value.trim();
    let bytes = value.as_bytes();
    let fixed_shape = bytes.len() >= 20
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && matches!(bytes[10], b'T' | b't')
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes[..19]
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 4 | 7 | 10 | 13 | 16) || byte.is_ascii_digit());
    let utc_suffix = bytes.last().is_some_and(|byte| matches!(byte, b'Z' | b'z'));
    let fractional_shape = bytes.len() == 20
        || (bytes.len() > 21
            && bytes[19] == b'.'
            && bytes[20..bytes.len() - 1].iter().all(u8::is_ascii_digit));
    if !fixed_shape || !utc_suffix || !fractional_shape {
        return Err(
            "iCloud Calendar times must be UTC RFC3339 values such as 2026-07-24T09:00:00Z."
                .to_string(),
        );
    }

    Ok(format!(
        "{}{}{}T{}{}{}Z",
        &value[0..4],
        &value[5..7],
        &value[8..10],
        &value[11..13],
        &value[14..16],
        &value[17..19]
    ))
}

/// Discovers the account's calendars and returns VEVENTs across all of them
/// within the requested UTC window, sorted by start time.
pub fn fetch_events_in_range(
    apple_id: &str,
    app_password: &str,
    time_min_rfc3339: &str,
    time_max_rfc3339: &str,
) -> Result<Vec<CalendarEvent>, String> {
    let (client, list_base, calendars) = dav::discover_collections(&CALENDARS, apple_id, app_password)?;

    let time_min = compact_utc_rfc3339(time_min_rfc3339)?;
    let time_max = compact_utc_rfc3339(time_max_rfc3339)?;
    if time_min >= time_max {
        return Err("iCloud Calendar's end time must be after its start time.".to_string());
    }
    let query_body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<C:calendar-query xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:prop>
    <C:calendar-data>
      <C:expand start="{time_min}" end="{time_max}"/>
    </C:calendar-data>
  </D:prop>
  <C:filter>
    <C:comp-filter name="VCALENDAR">
      <C:comp-filter name="VEVENT">
        <C:time-range start="{time_min}" end="{time_max}"/>
      </C:comp-filter>
    </C:comp-filter>
  </C:filter>
</C:calendar-query>"#
    );

    let mut all_events = Vec::new();
    for calendar in calendars.iter().take(10) {
        for ics_block in dav::report_blocks(&client, &list_base, calendar, apple_id, app_password, &query_body, b"calendar-data") {
            for vevent in parse_vevents(&ics_block) {
                all_events.push(CalendarEvent {
                    calendar_name: calendar.display_name.clone(),
                    summary: vevent.summary,
                    start: vevent.start,
                    end: vevent.end,
                    all_day: vevent.all_day,
                });
            }
        }
    }

    all_events.sort_by(|a, b| a.start.cmp(&b.start));
    Ok(all_events)
}

const VTODO_QUERY_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<C:calendar-query xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:prop>
    <C:calendar-data/>
  </D:prop>
  <C:filter>
    <C:comp-filter name="VCALENDAR">
      <C:comp-filter name="VTODO"/>
    </C:comp-filter>
  </C:filter>
</C:calendar-query>"#;

/// Discovers the account's reminder lists — exposed by iCloud as ordinary
/// calendar collections that happen to hold VTODOs instead of VEVENTs — and
/// returns incomplete reminders across all of them, capped at `max_results`.
/// Rather than trying to detect which collections are "reminder lists" via
/// their `supported-calendar-component-set`, this just asks every discovered
/// calendar for VTODOs: an events-only calendar simply comes back empty,
/// which is harmless and keeps this in step with the same best-effort,
/// per-calendar tolerance `fetch_upcoming_events` already uses.
pub fn fetch_reminders(
    apple_id: &str,
    app_password: &str,
    max_results: usize,
) -> Result<Vec<ReminderItem>, String> {
    let (client, list_base, calendars) = dav::discover_collections(&CALENDARS, apple_id, app_password)?;

    let mut all_reminders = Vec::new();
    for calendar in calendars.iter().take(10) {
        for ics_block in dav::report_blocks(&client, &list_base, calendar, apple_id, app_password, VTODO_QUERY_BODY, b"calendar-data") {
            for vtodo in parse_vtodos(&ics_block) {
                if vtodo.completed {
                    continue;
                }
                all_reminders.push(ReminderItem {
                    list_name: calendar.display_name.clone(),
                    title: vtodo.summary,
                    due: vtodo.due,
                });
            }
        }
    }

    // Reminders with a due date sort first (soonest first); undated ones
    // keep their discovery order at the end.
    all_reminders.sort_by(|a, b| match (&a.due, &b.due) {
        (Some(a_due), Some(b_due)) => a_due.cmp(b_due),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    all_reminders.truncate(max_results.clamp(1, 50));
    Ok(all_reminders)
}

// ---------------------------------------------------------------------------
// Writes — deliberately narrow: create a brand-new VEVENT/VTODO only. No
// edit, no delete. Used by the channel-agent confirm-by-reply action system
// (see `channel_agents::PendingChannelAction`), never called without the
// person having already confirmed the exact action.
// ---------------------------------------------------------------------------

fn escape_ics_text(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

fn fold_ics_lines(lines: &[String]) -> String {
    let mut folded = Vec::new();
    for line in lines {
        let mut remaining = line.as_str();
        let mut first = true;
        while !remaining.is_empty() {
            let byte_budget = if first { 75 } else { 74 };
            let mut split_at = 0;
            for (index, ch) in remaining.char_indices() {
                let end = index + ch.len_utf8();
                if end > byte_budget {
                    break;
                }
                split_at = end;
            }
            if split_at == 0 {
                split_at = remaining
                    .char_indices()
                    .next()
                    .map(|(_, ch)| ch.len_utf8())
                    .unwrap_or(remaining.len());
            }
            let prefix = if first { "" } else { " " };
            folded.push(format!("{prefix}{}", &remaining[..split_at]));
            remaining = &remaining[split_at..];
            first = false;
        }
        if line.is_empty() {
            folded.push(String::new());
        }
    }
    folded.join("\r\n") + "\r\n"
}

const SUPPORTED_COMPONENT_PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<A:propfind xmlns:A="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <A:prop>
    <C:supported-calendar-component-set/>
  </A:prop>
</A:propfind>"#;

/// Namespace-agnostic scan for `<comp name="X"/>` — used to tell an event
/// calendar apart from a reminder list without guessing from the display
/// name, which iCloud gives no fixed convention for.
fn xml_contains_comp_name(xml: &str, component: &str) -> bool {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(e)) | Ok(quick_xml::events::Event::Empty(e))
                if e.local_name().as_ref() == b"comp" =>
            {
                for attr in e.attributes().flatten() {
                    if attr.key.local_name().as_ref() == b"name"
                        && String::from_utf8_lossy(&attr.value).eq_ignore_ascii_case(component)
                    {
                        return true;
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => return false,
            _ => {}
        }
        buf.clear();
    }
}

fn calendar_supports_component(
    client: &reqwest::blocking::Client,
    calendar_url: &str,
    apple_id: &str,
    app_password: &str,
    component: &str,
) -> bool {
    let Ok(response) = dav::dav_request(
        client,
        Method::from_bytes(b"PROPFIND").unwrap(),
        calendar_url,
        apple_id,
        app_password,
        "0",
        SUPPORTED_COMPONENT_PROPFIND_BODY,
    ) else {
        return false;
    };
    if !response.status().is_success() {
        return false;
    }
    let Ok(body) = response.text() else {
        return false;
    };
    xml_contains_comp_name(&body, component)
}

/// Picks a calendar collection to create a new VEVENT/VTODO in. Prefers
/// whichever discovered collection actually advertises the component in its
/// `supported-calendar-component-set`; falls back to the first calendar if
/// none answer that property (some accounts don't), since attempting the
/// create is more useful than refusing outright.
fn discover_component_calendar(
    apple_id: &str,
    app_password: &str,
    component: &str,
) -> Result<(reqwest::blocking::Client, String), String> {
    let (client, list_base, calendars) = dav::discover_collections(&CALENDARS, apple_id, app_password)?;
    for calendar in calendars.iter().take(10) {
        let Ok(calendar_url) = dav::resolve_href(&list_base, &calendar.href) else {
            continue;
        };
        if calendar_supports_component(&client, &calendar_url, apple_id, app_password, component) {
            return Ok((client, calendar_url));
        }
    }
    let first = calendars
        .first()
        .ok_or_else(|| "No calendars were found in your iCloud account.".to_string())?;
    let calendar_url = dav::resolve_href(&list_base, &first.href)?;
    Ok((client, calendar_url))
}

fn current_dtstamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    crate::commands::format_unix_seconds_rfc3339_utc(now).replace(['-', ':'], "")
}

/// Builds the URL for a new resource inside a collection. `calendar_url` is
/// a collection (directory-style) URL that may or may not already end in
/// `/` depending on how the server returned it — trimming any existing
/// slash before adding exactly one back normalizes both cases, instead of
/// naively concatenating and sometimes landing on `.../calendarUID.ics`
/// with no separator at all.
fn resource_put_url(calendar_url: &str, uid: &uuid::Uuid) -> String {
    format!("{}/{uid}.ics", calendar_url.trim_end_matches('/'))
}

/// Creates a new event on whichever calendar collection supports VEVENT.
/// `start_rfc3339`/`end_rfc3339` are assumed UTC (`"2026-07-22T09:00:00Z"`
/// shape) — the same accepted simplification the channel-agent date parsing
/// already makes, since there's no timezone negotiation with a chat message.
pub fn create_event(
    apple_id: &str,
    app_password: &str,
    summary: &str,
    description: Option<&str>,
    start_rfc3339: &str,
    end_rfc3339: &str,
) -> Result<(), String> {
    let (client, calendar_url) = discover_component_calendar(apple_id, app_password, "VEVENT")?;
    let start = compact_utc_rfc3339(start_rfc3339)?;
    let end = compact_utc_rfc3339(end_rfc3339)?;
    if start >= end {
        return Err("The iCloud Calendar event end time must be after its start time.".to_string());
    }
    let mut fields = vec![
        format!("DTSTART:{start}"),
        format!("DTEND:{end}"),
        format!("SUMMARY:{}", escape_ics_text(summary)),
    ];
    if let Some(description) = description.filter(|value| !value.trim().is_empty()) {
        fields.push(format!("DESCRIPTION:{}", escape_ics_text(description)));
    }
    put_new(&client, &calendar_url, apple_id, app_password, "VEVENT", fields)
}

/// Saves one new VEVENT or VTODO in a calendar.
fn put_new(
    client: &reqwest::blocking::Client,
    calendar_url: &str,
    apple_id: &str,
    app_password: &str,
    component: &str,
    fields: Vec<String>,
) -> Result<(), String> {
    let uid = uuid::Uuid::new_v4();
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//GreenCube//Agent Actions//EN".to_string(),
        format!("BEGIN:{component}"),
        format!("UID:{uid}@greencube.local"),
        format!("DTSTAMP:{}", current_dtstamp()),
    ];
    lines.extend(fields);
    lines.extend([format!("END:{component}"), "END:VCALENDAR".to_string()]);
    let response = dav::dav_put(
        client,
        &resource_put_url(calendar_url, &uid),
        apple_id,
        app_password,
        "text/calendar; charset=utf-8",
        &fold_ics_lines(&lines),
    )?;
    dav::friendly_status_error(response.status()).map_or(Ok(()), Err)
}

/// Creates a new reminder on whichever calendar collection supports VTODO.
pub fn create_reminder(
    apple_id: &str,
    app_password: &str,
    title: &str,
    due_rfc3339: Option<&str>,
) -> Result<(), String> {
    let (client, calendar_url) = discover_component_calendar(apple_id, app_password, "VTODO")?;
    let mut fields =
        vec![format!("SUMMARY:{}", escape_ics_text(title)), "STATUS:NEEDS-ACTION".to_string()];
    if let Some(due) = due_rfc3339 {
        fields.push(format!("DUE:{}", compact_utc_rfc3339(due)?));
    }
    put_new(&client, &calendar_url, apple_id, app_password, "VTODO", fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_put_url_inserts_separator_regardless_of_trailing_slash() {
        let uid = uuid::Uuid::nil();
        assert_eq!(
            resource_put_url("https://p36-caldav.icloud.com/123/calendars/home/", &uid),
            format!("https://p36-caldav.icloud.com/123/calendars/home/{uid}.ics"),
        );
        // Without a fix, this shape (no trailing slash from the server) is
        // exactly what produced the malformed "...homeUID.ics" bug.
        assert_eq!(
            resource_put_url("https://p36-caldav.icloud.com/123/calendars/home", &uid),
            format!("https://p36-caldav.icloud.com/123/calendars/home/{uid}.ics"),
        );
    }

    #[test]
    fn parse_vtodos_reads_summary_due_and_status() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nSUMMARY:Buy milk\r\nDUE:20260722T090000Z\r\nSTATUS:NEEDS-ACTION\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
        let todos = parse_vtodos(ics);
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0].summary, "Buy milk");
        assert_eq!(todos[0].due, Some("2026-07-22T09:00:00Z".to_string()));
        assert!(!todos[0].completed);
    }

    #[test]
    fn parse_vtodos_marks_completed_status() {
        let ics = "BEGIN:VTODO\r\nSUMMARY:Done thing\r\nSTATUS:COMPLETED\r\nEND:VTODO\r\n";
        let todos = parse_vtodos(ics);
        assert_eq!(todos.len(), 1);
        assert!(todos[0].completed);
    }

    #[test]
    fn parse_vtodos_defaults_untitled_and_no_due() {
        let ics = "BEGIN:VTODO\r\nEND:VTODO\r\n";
        let todos = parse_vtodos(ics);
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0].summary, "(untitled reminder)");
        assert_eq!(todos[0].due, None);
    }

    #[test]
    fn compact_utc_rfc3339_accepts_seconds_and_fractional_seconds() {
        assert_eq!(
            compact_utc_rfc3339("2026-07-24T09:10:11Z").unwrap(),
            "20260724T091011Z"
        );
        assert_eq!(
            compact_utc_rfc3339("2026-07-24T09:10:11.123Z").unwrap(),
            "20260724T091011Z"
        );
    }

    #[test]
    fn compact_utc_rfc3339_rejects_offsets_and_malformed_values() {
        assert!(compact_utc_rfc3339("2026-07-24T09:10:11+02:00").is_err());
        assert!(compact_utc_rfc3339("tomorrow at nine").is_err());
    }

    #[test]
    fn escape_ics_text_escapes_special_characters_in_order() {
        assert_eq!(escape_ics_text("a; b, c\\d\ne"), "a\\; b\\, c\\\\d\\ne");
    }

    #[test]
    fn generated_ics_folds_long_utf8_lines_without_losing_text() {
        let line = format!("SUMMARY:{}", "Café meeting ".repeat(12));
        let folded = fold_ics_lines(std::slice::from_ref(&line));
        assert!(folded.lines().all(|part| part.len() <= 75));
        assert_eq!(dav::unfold_lines(&folded), vec![line]);
    }

    #[test]
    fn xml_contains_comp_name_finds_vtodo_but_not_vevent() {
        let xml = r#"<d:multistatus xmlns:d="DAV:" xmlns:cal="urn:ietf:params:xml:ns:caldav">
  <d:response><d:propstat><d:prop>
    <cal:supported-calendar-component-set>
      <cal:comp name="VTODO"/>
    </cal:supported-calendar-component-set>
  </d:prop></d:propstat></d:response>
</d:multistatus>"#;
        assert!(xml_contains_comp_name(xml, "VTODO"));
        assert!(xml_contains_comp_name(xml, "vtodo"));
        assert!(!xml_contains_comp_name(xml, "VEVENT"));
    }
}
