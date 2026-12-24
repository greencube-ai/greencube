//! Shared, protocol-agnostic WebDAV plumbing used by both the CalDAV client
//! (`crate::caldav` — calendars and reminders) and the CardDAV client
//! (`crate::carddav` — contacts) against iCloud. The redirect handling,
//! Basic Auth, and multistatus/`href` parsing are identical between the two
//! DAV flavors; only the request bodies (CalDAV vs CardDAV XML namespaces)
//! and the leaf data being extracted (`calendar-data` vs `address-data`)
//! differ, so those stay in their own modules.

use std::time::Duration;

use quick_xml::events::Event;
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::Method;

const MAX_REDIRECTS: u8 = 5;

/// A dedicated client with redirects DISABLED. iCloud's root DAV endpoints
/// always 302 to a per-account partition host (e.g. p36-caldav.icloud.com);
/// if reqwest's own redirect policy followed that automatically it would
/// strip the Authorization header on the cross-host hop (a sane default for
/// arbitrary sites, wrong here — every hop is the same authenticated
/// account), producing a silent 401 on the redirected request. Redirects are
/// followed by hand in `dav_request` instead, re-attaching Basic Auth every
/// time.
pub fn dav_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| format!("Failed to prepare the iCloud connection: {e}"))
}

pub fn resolve_href(base_url: &str, href: &str) -> Result<String, String> {
    let base = validate_icloud_url(base_url)?;
    let resolved = base
        .join(href)
        .map_err(|e| format!("Failed to resolve an iCloud URL: {e}"))?;
    validate_icloud_parsed_url(resolved).map(|url| url.to_string())
}

fn validate_icloud_url(url: &str) -> Result<reqwest::Url, String> {
    let parsed =
        reqwest::Url::parse(url).map_err(|e| format!("Failed to parse an iCloud URL: {e}"))?;
    validate_icloud_parsed_url(parsed)
}

fn validate_icloud_parsed_url(url: reqwest::Url) -> Result<reqwest::Url, String> {
    let host = url
        .host_str()
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| "iCloud returned a URL without a host.".to_string())?;
    let trusted_host = host == "icloud.com" || host.ends_with(".icloud.com");
    if url.scheme() != "https"
        || !trusted_host
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(
            "iCloud returned an unsafe redirect or resource URL; the request was stopped before sending credentials."
                .to_string(),
        );
    }
    Ok(url)
}

pub fn dav_request(
    client: &Client,
    method: Method,
    url: &str,
    apple_id: &str,
    app_password: &str,
    depth: &str,
    body: &str,
) -> Result<Response, String> {
    follow_redirects(url, |url| {
        client
            .request(method.clone(), url)
            .basic_auth(apple_id, Some(app_password))
            .header("Depth", depth)
            .header(reqwest::header::CONTENT_TYPE, "application/xml; charset=utf-8")
            .body(body.to_string())
    })
}

fn follow_redirects(url: &str, request: impl Fn(&str) -> RequestBuilder) -> Result<Response, String> {
    let mut current_url = validate_icloud_url(url)?.to_string();
    for _ in 0..MAX_REDIRECTS {
        let response =
            request(&current_url).send().map_err(|e| format!("Could not reach iCloud: {e}"))?;
        if !response.status().is_redirection() {
            return Ok(response);
        }
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .ok_or("iCloud redirected without saying where to.")?;
        current_url = resolve_href(&current_url, location)?;
    }
    Err("Too many redirects while reaching iCloud.".to_string())
}

/// PUT a new resource — used only by the calendar/reminder "create" writes.
/// Kept separate from `dav_request` since every other verb this app uses
/// (PROPFIND/REPORT) always sends the same XML content type, while PUT here
/// always sends an iCalendar body; giving PUT its own content-type avoids
/// parameterizing every read call for a case that only ever has one shape.
pub fn dav_put(
    client: &Client,
    url: &str,
    apple_id: &str,
    app_password: &str,
    content_type: &str,
    body: &str,
) -> Result<Response, String> {
    follow_redirects(url, |url| {
        client
            .request(Method::PUT, url)
            .basic_auth(apple_id, Some(app_password))
            .header(reqwest::header::CONTENT_TYPE, content_type)
            .header(reqwest::header::IF_NONE_MATCH, "*")
            .body(body.to_string())
    })
}

pub fn friendly_status_error(status: reqwest::StatusCode) -> Option<String> {
    match status.as_u16() {
        401 | 403 => Some(
            "Apple rejected that Apple ID and app-specific password. Double-check both, and make sure the app-specific password hasn't been revoked.".to_string(),
        ),
        200..=299 => None,
        other => Some(format!("iCloud returned an unexpected response ({other}).")),
    }
}

// ---------------------------------------------------------------------------
// XML (multistatus) parsing — namespace-agnostic on purpose. iCloud and other
// DAV servers vary in which prefix they use for the same element ("d:href"
// vs "D:href" vs unprefixed), so matching on `local_name()` (which quick-xml
// already strips the prefix from) is far more robust than hard-coding one.
// This only reads the handful of leaf values any of these clients need — it
// is not a general multistatus parser.
// ---------------------------------------------------------------------------

pub fn extract_first_href(xml: &str) -> Option<String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut in_href = false;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.local_name().as_ref() == b"href" => in_href = true,
            Ok(Event::Text(t)) if in_href => {
                let value = t
                    .xml_content(quick_xml::XmlVersion::Implicit1_0)
                    .ok()?
                    .trim()
                    .to_string();
                if !value.is_empty() {
                    return Some(value);
                }
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == b"href" => in_href = false,
            Ok(Event::Eof) => return None,
            Err(_) => return None,
            _ => {}
        }
        buf.clear();
    }
}

/// Reads the nested `<href>` belonging to one specific DAV property. A
/// multistatus response normally starts with the resource's own `<href>`,
/// before properties such as `<current-user-principal>` or
/// `<calendar-home-set>`. Taking the first href in the document therefore
/// points discovery back at the resource that was just queried instead of at
/// the advertised principal/home collection.
pub fn extract_property_href(xml: &str, property_tag: &[u8]) -> Option<String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut in_property = false;
    let mut in_href = false;
    let mut href = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.local_name().as_ref() == property_tag => {
                in_property = true;
                href.clear();
            }
            Ok(Event::Start(e)) if in_property && e.local_name().as_ref() == b"href" => {
                in_href = true;
            }
            Ok(Event::Text(t)) if in_href => {
                href.push_str(&t.xml_content(quick_xml::XmlVersion::Implicit1_0).ok()?);
            }
            Ok(Event::CData(t)) if in_href => {
                href.push_str(&String::from_utf8_lossy(t.as_ref()));
            }
            Ok(Event::End(e)) if in_property && e.local_name().as_ref() == b"href" => {
                in_href = false;
                let href = href.trim();
                if !href.is_empty() {
                    return Some(href.to_string());
                }
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == property_tag => {
                in_property = false;
                in_href = false;
                href.clear();
            }
            Ok(Event::Eof) | Err(_) => return None,
            _ => {}
        }
        buf.clear();
    }
}

pub struct DiscoveredCollection {
    pub href: String,
    pub display_name: String,
}

/// Finds every `<response>` in a multistatus body whose `resourcetype`
/// contains a child element with the given local name (`calendar` for
/// CalDAV, `addressbook` for CardDAV), returning its `href` + `displayname`.
pub fn extract_collections(xml: &str, resourcetype_tag: &[u8]) -> Vec<DiscoveredCollection> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut collections = Vec::new();

    let mut in_response = false;
    let mut in_href = false;
    let mut in_displayname = false;
    let mut in_resourcetype = false;
    let mut current_href = String::new();
    let mut current_name = String::new();
    let mut matches_type = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"response" => {
                    in_response = true;
                    current_href.clear();
                    current_name.clear();
                    matches_type = false;
                }
                b"href" if in_response => in_href = true,
                b"displayname" if in_response => in_displayname = true,
                b"resourcetype" if in_response => in_resourcetype = true,
                tag if in_resourcetype && tag == resourcetype_tag => matches_type = true,
                _ => {}
            },
            Ok(Event::Empty(e)) => {
                if in_resourcetype && e.local_name().as_ref() == resourcetype_tag {
                    matches_type = true;
                }
            }
            Ok(Event::Text(t)) => {
                let text = t
                    .xml_content(quick_xml::XmlVersion::Implicit1_0)
                    .unwrap_or_default();
                if in_href {
                    current_href.push_str(&text);
                } else if in_displayname {
                    current_name.push_str(&text);
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"href" => in_href = false,
                b"displayname" => in_displayname = false,
                b"resourcetype" => in_resourcetype = false,
                b"response" => {
                    in_response = false;
                    let href = current_href.trim();
                    if matches_type && !href.is_empty() {
                        let name = current_name.trim();
                        collections.push(DiscoveredCollection {
                            href: href.to_string(),
                            display_name: if name.is_empty() {
                                "Untitled".to_string()
                            } else {
                                name.to_string()
                            },
                        });
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    collections
}

/// Extracts every occurrence of a text-bearing leaf element by local name —
/// `calendar-data` blocks (CalDAV) or `address-data` blocks (CardDAV) from a
/// REPORT multistatus response.
pub fn extract_data_blocks(xml: &str, tag: &[u8]) -> Vec<String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut blocks = Vec::new();
    let mut in_data = false;
    let mut current = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.local_name().as_ref() == tag => {
                in_data = true;
                current.clear();
            }
            Ok(Event::Text(t)) if in_data => {
                current.push_str(
                    &t.xml_content(quick_xml::XmlVersion::Implicit1_0)
                        .unwrap_or_default(),
                );
            }
            Ok(Event::CData(t)) if in_data => {
                current.push_str(&String::from_utf8_lossy(t.as_ref()));
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == tag => {
                in_data = false;
                if !current.trim().is_empty() {
                    blocks.push(current.clone());
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    blocks
}

pub const PRINCIPAL_PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<A:propfind xmlns:A="DAV:">
  <A:prop>
    <A:current-user-principal/>
  </A:prop>
</A:propfind>"#;

/// Discovers the account's `current-user-principal`, the entry point every
/// other discovery step (calendar-home-set, addressbook-home-set) hangs off.
pub fn discover_principal_url(
    client: &Client,
    root: &str,
    apple_id: &str,
    app_password: &str,
) -> Result<String, String> {
    let (base, body) = propfind(client, root, apple_id, app_password, "0", PRINCIPAL_PROPFIND_BODY)?;
    let href = extract_property_href(&body, b"current-user-principal")
        .ok_or_else(|| "Could not find your iCloud account's principal.".to_string())?;
    resolve_href(&base, &href)
}

/// The address that answered and its reply.
fn propfind(
    client: &Client,
    url: &str,
    apple_id: &str,
    app_password: &str,
    depth: &str,
    body: &str,
) -> Result<(String, String), String> {
    let method = Method::from_bytes(b"PROPFIND").unwrap();
    let response = dav_request(client, method, url, apple_id, app_password, depth, body)?;
    if let Some(message) = friendly_status_error(response.status()) {
        return Err(message);
    }
    let base = response.url().to_string();
    let reply = response.text().map_err(|e| format!("Failed to read iCloud's response: {e}"))?;
    Ok((base, reply))
}

/// Where an account keeps its calendars or its address books, and how to ask for them.
pub struct Home {
    pub root: &'static str,
    pub home_query: &'static str,
    pub home_tag: &'static [u8],
    pub list_query: &'static str,
    pub resourcetype: &'static [u8],
    pub no_home: &'static str,
    pub no_collections: &'static str,
}

/// The account's calendars or address books, and the address each `href` resolves against.
pub fn discover_collections(
    home: &Home,
    apple_id: &str,
    app_password: &str,
) -> Result<(Client, String, Vec<DiscoveredCollection>), String> {
    let client = dav_client()?;
    let principal_url = discover_principal_url(&client, home.root, apple_id, app_password)?;
    let (base, reply) = propfind(&client, &principal_url, apple_id, app_password, "0", home.home_query)?;
    let home_href = extract_property_href(&reply, home.home_tag).ok_or(home.no_home)?;
    let home_url = resolve_href(&base, &home_href)?;
    let (base, reply) = propfind(&client, &home_url, apple_id, app_password, "1", home.list_query)?;
    let collections = extract_collections(&reply, home.resourcetype);
    if collections.is_empty() {
        return Err(home.no_collections.to_string());
    }
    Ok((client, base, collections))
}

/// What one collection answers to a REPORT, a block per item. Nothing when it doesn't answer: one
/// failing shouldn't blank out the others.
pub fn report_blocks(
    client: &Client,
    base: &str,
    collection: &DiscoveredCollection,
    apple_id: &str,
    app_password: &str,
    query: &str,
    tag: &[u8],
) -> Vec<String> {
    let method = Method::from_bytes(b"REPORT").unwrap();
    resolve_href(base, &collection.href)
        .and_then(|url| dav_request(client, method, &url, apple_id, app_password, "1", query))
        .ok()
        .filter(|response| response.status().is_success())
        .and_then(|response| response.text().ok())
        .map(|reply| extract_data_blocks(&reply, tag))
        .unwrap_or_default()
}

/// Un-fold RFC 5545 line continuations (vCard folds the same way): a line beginning with a space or tab
/// is a continuation of the previous line, with that one leading whitespace
/// character removed. Long SUMMARY/description lines are routinely wrapped
/// this way — without unfolding, a summary can be truncated mid-word at 75
/// octets.
pub fn unfold_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw_line in text.split(['\r', '\n']) {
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

/// iCalendar and vCard text as it reads, on one line.
pub fn unescape_text(value: &str) -> String {
    value
        .replace("\\N", "\n")
        .replace("\\n", "\n")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
        .replace('\n', " ")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIXED_MULTISTATUS: &str = r#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:" xmlns:cal="urn:ietf:params:xml:ns:caldav" xmlns:card="urn:ietf:params:xml:ns:carddav">
  <d:response>
    <d:href>/123/calendars/home/</d:href>
    <d:propstat><d:prop>
      <d:resourcetype><d:collection/></d:resourcetype>
      <d:displayname>Home Folder</d:displayname>
    </d:prop></d:propstat>
  </d:response>
  <d:response>
    <d:href>/123/calendars/work/</d:href>
    <d:propstat><d:prop>
      <d:resourcetype><d:collection/><cal:calendar/></d:resourcetype>
      <d:displayname>Work</d:displayname>
    </d:prop></d:propstat>
  </d:response>
  <d:response>
    <d:href>/123/contacts/all/</d:href>
    <d:propstat><d:prop>
      <d:resourcetype><d:collection/><card:addressbook/></d:resourcetype>
      <d:displayname>All Contacts</d:displayname>
    </d:prop></d:propstat>
  </d:response>
</d:multistatus>"#;

    #[test]
    fn extract_collections_matches_only_the_requested_resourcetype() {
        let calendars = extract_collections(MIXED_MULTISTATUS, b"calendar");
        assert_eq!(calendars.len(), 1);
        assert_eq!(calendars[0].href, "/123/calendars/work/");
        assert_eq!(calendars[0].display_name, "Work");

        let addressbooks = extract_collections(MIXED_MULTISTATUS, b"addressbook");
        assert_eq!(addressbooks.len(), 1);
        assert_eq!(addressbooks[0].href, "/123/contacts/all/");
        assert_eq!(addressbooks[0].display_name, "All Contacts");
    }

    #[test]
    fn extract_data_blocks_reads_named_leaf_element() {
        let xml = r#"<d:multistatus xmlns:d="DAV:" xmlns:card="urn:ietf:params:xml:ns:carddav">
  <d:response><d:propstat><d:prop>
    <card:address-data>BEGIN:VCARD\nFN:Test\nEND:VCARD</card:address-data>
  </d:prop></d:propstat></d:response>
</d:multistatus>"#;
        let blocks = extract_data_blocks(xml, b"address-data");
        assert_eq!(blocks.len(), 1);
        assert!(blocks[0].contains("FN:Test"));
    }

    #[test]
    fn extract_property_href_ignores_the_response_resource_href() {
        let xml = r#"<d:multistatus xmlns:d="DAV:">
  <d:response>
    <d:href>/</d:href>
    <d:propstat><d:prop>
      <d:current-user-principal><d:href>/123/principal/</d:href></d:current-user-principal>
    </d:prop></d:propstat>
  </d:response>
</d:multistatus>"#;
        assert_eq!(
            extract_property_href(xml, b"current-user-principal").as_deref(),
            Some("/123/principal/")
        );
    }

    #[test]
    fn resolve_href_only_allows_https_icloud_targets() {
        assert_eq!(
            resolve_href(
                "https://caldav.icloud.com/",
                "https://p36-caldav.icloud.com/123/principal/"
            )
            .expect("trusted iCloud URL"),
            "https://p36-caldav.icloud.com/123/principal/"
        );
        assert!(resolve_href(
            "https://caldav.icloud.com/",
            "https://caldav.icloud.com.attacker.example/steal"
        )
        .is_err());
        assert!(resolve_href("https://caldav.icloud.com/", "http://caldav.icloud.com/").is_err());
        assert!(resolve_href(
            "https://caldav.icloud.com/",
            "https://user:password@caldav.icloud.com/"
        )
        .is_err());
    }
}
