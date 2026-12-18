//! Minimal read-only CardDAV client for iCloud Contacts. Same shape as
//! `crate::caldav`, and reuses its DAV-layer plumbing from `crate::dav` —
//! only the discovery namespace (`addressbook-home-set` instead of
//! `calendar-home-set`) and the leaf format (vCard instead of iCalendar)
//! differ. No write support, no group/vCard-photo handling.
//!
//! iCloud has no OAuth for contacts either — same Apple ID + app-specific
//! password as Calendar and Mail.

use reqwest::Method;

use crate::dav;

const ICLOUD_CARDDAV_ROOT: &str = "https://contacts.icloud.com/";

pub struct Contact {
    pub name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
}

// ---------------------------------------------------------------------------
// vCard (RFC 6350) — just enough FN/EMAIL/TEL extraction for a directory
// line. Line folding is identical to iCalendar's, so the unfold logic mirrors
// `crate::caldav::unfold_ics_lines`.
// ---------------------------------------------------------------------------

fn unfold_vcard_lines(vcard: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw_line in vcard.split(['\r', '\n']) {
        if raw_line.is_empty() {
            continue;
        }
        if (raw_line.starts_with(' ') || raw_line.starts_with('\t')) && !lines.is_empty() {
            if let Some(last) = lines.last_mut() {
                last.push_str(&raw_line[1..]);
            }
        } else {
            lines.push(raw_line.to_string());
        }
    }
    lines
}

fn unescape_vcard_text(value: &str) -> String {
    value
        .replace("\\n", " ")
        .replace("\\N", " ")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
        .trim()
        .to_string()
}

fn parse_vcards(text: &str) -> Vec<Contact> {
    let lines = unfold_vcard_lines(text);
    let mut contacts = Vec::new();
    let mut in_card = false;
    let mut fn_name = String::new();
    let mut n_name = String::new();
    let mut email: Option<String> = None;
    let mut phone: Option<String> = None;

    for line in &lines {
        if line.eq_ignore_ascii_case("BEGIN:VCARD") {
            in_card = true;
            fn_name.clear();
            n_name.clear();
            email = None;
            phone = None;
            continue;
        }
        if line.eq_ignore_ascii_case("END:VCARD") {
            if in_card {
                let name = if !fn_name.is_empty() {
                    fn_name.clone()
                } else if !n_name.is_empty() {
                    n_name.clone()
                } else {
                    "(unnamed contact)".to_string()
                };
                if email.is_some() || phone.is_some() || name != "(unnamed contact)" {
                    contacts.push(Contact {
                        name,
                        email: email.clone(),
                        phone: phone.clone(),
                    });
                }
            }
            in_card = false;
            continue;
        }
        if !in_card {
            continue;
        }

        let Some(colon_idx) = line.find(':') else {
            continue;
        };
        let (key_part, value) = line.split_at(colon_idx);
        let value = unescape_vcard_text(&value[1..]);
        let key_upper = key_part.to_ascii_uppercase();
        let key = key_upper
            .split(';')
            .next()
            .unwrap_or("")
            .rsplit('.')
            .next()
            .unwrap_or("");

        match key {
            "FN" => fn_name = value,
            "N" => {
                // N is "Family;Given;Middle;Prefix;Suffix" — build a
                // readable "Given Family" fallback for cards missing FN.
                let parts: Vec<&str> = value.split(';').collect();
                let family = parts.first().copied().unwrap_or_default();
                let given = parts.get(1).copied().unwrap_or_default();
                n_name = [given, family]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
            }
            "EMAIL" if email.is_none() && !value.is_empty() => email = Some(value),
            "TEL" if phone.is_none() && !value.is_empty() => phone = Some(value),
            _ => {}
        }
    }
    contacts
}

// ---------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------

const HOME_SET_PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<A:propfind xmlns:A="DAV:" xmlns:C="urn:ietf:params:xml:ns:carddav">
  <A:prop>
    <C:addressbook-home-set/>
  </A:prop>
</A:propfind>"#;

const ADDRESSBOOK_LIST_PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<A:propfind xmlns:A="DAV:">
  <A:prop>
    <A:resourcetype/>
    <A:displayname/>
  </A:prop>
</A:propfind>"#;

const ADDRESS_DATA_REPORT_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<C:addressbook-query xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:carddav">
  <D:prop>
    <C:address-data>
      <C:prop name="FN"/>
      <C:prop name="N"/>
      <C:prop name="EMAIL"/>
      <C:prop name="TEL"/>
    </C:address-data>
  </D:prop>
  <C:filter/>
</C:addressbook-query>"#;

/// Confirms an Apple ID + app-specific password authenticate against the
/// CardDAV endpoint (kept separate from `crate::caldav::validate_credentials`
/// since Contacts and Calendar live on different iCloud hosts).
pub fn validate_credentials(apple_id: &str, app_password: &str) -> Result<(), String> {
    let client = dav::dav_client()?;
    dav::discover_principal_url(&client, ICLOUD_CARDDAV_ROOT, apple_id, app_password)?;
    Ok(())
}

/// Discovers the account's address books and returns a bounded directory
/// snapshot across all of them, capped at `max_results`. This is a fixed
/// context blurb injected once per prompt (see
/// `commands::gather_agent_tool_context`), not a search tool — the model
/// cannot ask this for a specific person, so the cap keeps a large contact
/// list from crowding out everything else in a local model's context window.
pub fn fetch_contacts(
    apple_id: &str,
    app_password: &str,
    max_results: usize,
) -> Result<Vec<Contact>, String> {
    let client = dav::dav_client()?;
    let principal_url =
        dav::discover_principal_url(&client, ICLOUD_CARDDAV_ROOT, apple_id, app_password)?;

    let home_response = dav::dav_request(
        &client,
        Method::from_bytes(b"PROPFIND").unwrap(),
        &principal_url,
        apple_id,
        app_password,
        "0",
        HOME_SET_PROPFIND_BODY,
    )?;
    if let Some(message) = dav::friendly_status_error(home_response.status()) {
        return Err(message);
    }
    let home_base = home_response.url().to_string();
    let home_body = home_response
        .text()
        .map_err(|e| format!("Failed to read iCloud's response: {e}"))?;
    let home_href = dav::extract_property_href(&home_body, b"addressbook-home-set")
        .ok_or_else(|| "Could not find your iCloud address book.".to_string())?;
    let home_url = dav::resolve_href(&home_base, &home_href)?;

    let list_response = dav::dav_request(
        &client,
        Method::from_bytes(b"PROPFIND").unwrap(),
        &home_url,
        apple_id,
        app_password,
        "1",
        ADDRESSBOOK_LIST_PROPFIND_BODY,
    )?;
    if let Some(message) = dav::friendly_status_error(list_response.status()) {
        return Err(message);
    }
    let list_base = list_response.url().to_string();
    let list_body = list_response
        .text()
        .map_err(|e| format!("Failed to read iCloud's response: {e}"))?;
    let addressbooks = dav::extract_collections(&list_body, b"addressbook");
    if addressbooks.is_empty() {
        return Err("No address books were found in your iCloud account.".to_string());
    }

    let max_results = max_results.clamp(1, 50);
    let mut all_contacts = Vec::new();
    for addressbook in addressbooks.iter().take(5) {
        if all_contacts.len() >= max_results {
            break;
        }
        let Ok(addressbook_url) = dav::resolve_href(&list_base, &addressbook.href) else {
            continue;
        };
        let Ok(report_response) = dav::dav_request(
            &client,
            Method::from_bytes(b"REPORT").unwrap(),
            &addressbook_url,
            apple_id,
            app_password,
            "1",
            ADDRESS_DATA_REPORT_BODY,
        ) else {
            continue;
        };
        if !report_response.status().is_success() {
            continue;
        }
        let Ok(report_body) = report_response.text() else {
            continue;
        };
        for vcard_block in dav::extract_data_blocks(&report_body, b"address-data") {
            all_contacts.extend(parse_vcards(&vcard_block));
        }
    }

    all_contacts.truncate(max_results);
    Ok(all_contacts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_vcards_reads_fn_email_and_tel() {
        let vcard = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Jane Doe\r\nEMAIL:jane@example.com\r\nTEL:+1 555 0100\r\nEND:VCARD\r\n";
        let contacts = parse_vcards(vcard);
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].name, "Jane Doe");
        assert_eq!(contacts[0].email, Some("jane@example.com".to_string()));
        assert_eq!(contacts[0].phone, Some("+1 555 0100".to_string()));
    }

    #[test]
    fn parse_vcards_falls_back_to_n_when_fn_is_missing() {
        let vcard = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Doe;Jane;;;\r\nEND:VCARD\r\n";
        let contacts = parse_vcards(vcard);
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].name, "Jane Doe");
    }

    #[test]
    fn parse_vcards_handles_multiple_cards_and_line_folding() {
        let vcard = "BEGIN:VCARD\r\nFN:Long Na\r\n me Person\r\nEMAIL:a@example.com\r\nEND:VCARD\r\nBEGIN:VCARD\r\nFN:Second Contact\r\nEND:VCARD\r\n";
        let contacts = parse_vcards(vcard);
        assert_eq!(contacts.len(), 2);
        assert_eq!(contacts[0].name, "Long Name Person");
        assert_eq!(contacts[1].name, "Second Contact");
    }

    #[test]
    fn parse_vcards_accepts_apple_style_grouped_properties() {
        let vcard = "BEGIN:VCARD\r\nFN:Jane Doe\r\nitem1.EMAIL;type=INTERNET:jane@example.com\r\nitem2.TEL;type=CELL:+1 555 0100\r\nEND:VCARD\r\n";
        let contacts = parse_vcards(vcard);
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].email.as_deref(), Some("jane@example.com"));
        assert_eq!(contacts[0].phone.as_deref(), Some("+1 555 0100"));
    }

    #[test]
    fn addressbook_report_requests_only_the_fields_the_agent_uses() {
        assert!(ADDRESS_DATA_REPORT_BODY.contains(r#"<C:prop name="FN"/>"#));
        assert!(ADDRESS_DATA_REPORT_BODY.contains(r#"<C:prop name="EMAIL"/>"#));
        assert!(!ADDRESS_DATA_REPORT_BODY.contains("PHOTO"));
        assert!(ADDRESS_DATA_REPORT_BODY.contains("<C:filter/>"));
    }
}
