//! Minimal read-only IMAP client for iCloud Mail. Same access story as
//! Calendar/Contacts: no OAuth from Apple, so it authenticates with the
//! Apple ID + app-specific password already collected for those. Reads only
//! `ENVELOPE` (From/Subject/Date) for the most recent messages — never the
//! body — which sidesteps MIME multipart/HTML parsing entirely and keeps
//! this a context blurb generator, not a mail client.

use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use base64::Engine;
use imap_proto::types::{Address, Envelope};
use native_tls::TlsStream;

const ICLOUD_IMAP_HOST: &str = "imap.mail.me.com";
const ICLOUD_IMAP_PORT: u16 = 993;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const IO_TIMEOUT: Duration = Duration::from_secs(15);

pub struct MailMessage {
    pub from: String,
    pub subject: String,
    pub date: String,
}

fn imap_session(
    apple_id: &str,
    app_password: &str,
) -> Result<imap::Session<TlsStream<TcpStream>>, String> {
    let addrs = (ICLOUD_IMAP_HOST, ICLOUD_IMAP_PORT)
        .to_socket_addrs()
        .map_err(|e| format!("Could not resolve iCloud Mail's server: {e}"))?
        .take(4)
        .collect::<Vec<_>>();
    if addrs.is_empty() {
        return Err("Could not resolve iCloud Mail's server.".to_string());
    }

    // DNS commonly returns both IPv6 and IPv4. Trying only the first address
    // made a healthy account look disconnected on networks without IPv6.
    let mut last_error = None;
    let mut tcp = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(stream) => {
                tcp = Some(stream);
                break;
            }
            Err(error) => last_error = Some(error),
        }
    }
    let tcp = tcp.ok_or_else(|| {
        format!(
            "Could not reach iCloud Mail: {}",
            last_error
                .map(|error| error.to_string())
                .unwrap_or_else(|| "no reachable server address".to_string())
        )
    })?;
    tcp.set_read_timeout(Some(IO_TIMEOUT)).ok();
    tcp.set_write_timeout(Some(IO_TIMEOUT)).ok();

    let tls_connector = native_tls::TlsConnector::new()
        .map_err(|e| format!("Failed to prepare a secure connection to iCloud Mail: {e}"))?;
    let tls_stream = tls_connector
        .connect(ICLOUD_IMAP_HOST, tcp)
        .map_err(|e| format!("Failed to establish a secure connection to iCloud Mail: {e}"))?;

    let client = imap::Client::new(tls_stream);
    client.login(apple_id, app_password).map_err(|(e, _)| {
        format!("Apple rejected that Apple ID and app-specific password for iCloud Mail: {e}")
    })
}

/// Confirms an Apple ID + app-specific password authenticate against iCloud
/// Mail (kept separate from Calendar/Contacts validation since Mail lives on
/// a different Apple host and protocol entirely).
pub fn validate_credentials(apple_id: &str, app_password: &str) -> Result<(), String> {
    let mut session = imap_session(apple_id, app_password)?;
    let _ = session.logout();
    Ok(())
}

/// Reads the `max_results` most recent inbox messages' headers (From/
/// Subject/Date only — never the body), newest first.
pub fn fetch_recent_messages(
    apple_id: &str,
    app_password: &str,
    max_results: usize,
) -> Result<Vec<MailMessage>, String> {
    let mut session = imap_session(apple_id, app_password)?;

    let mailbox = session
        .select("INBOX")
        .map_err(|e| format!("Could not open your iCloud Mail inbox: {e}"))?;
    let exists = mailbox.exists as i64;
    if exists == 0 {
        let _ = session.logout();
        return Ok(Vec::new());
    }

    let max_results = max_results.clamp(1, 10) as i64;
    let start = (exists - max_results + 1).max(1);
    let seq_range = format!("{start}:{exists}");

    let fetches = session
        .fetch(&seq_range, "ENVELOPE")
        .map_err(|e| format!("Could not read your iCloud Mail inbox: {e}"))?;

    let mut messages: Vec<MailMessage> = fetches
        .iter()
        .filter_map(|fetch| fetch.envelope())
        .map(envelope_to_message)
        .collect();
    messages.reverse();

    let _ = session.logout();
    Ok(messages)
}

fn envelope_to_message(envelope: &Envelope) -> MailMessage {
    let subject = envelope
        .subject
        .map(|s| decode_mime_header(&String::from_utf8_lossy(s)))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "(no subject)".to_string());
    let from = envelope
        .from
        .as_ref()
        .and_then(|addrs| addrs.first())
        .map(format_address)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "(unknown sender)".to_string());
    let date = envelope
        .date
        .map(|d| String::from_utf8_lossy(d).trim().to_string())
        .unwrap_or_default();
    MailMessage {
        from,
        subject,
        date,
    }
}

fn format_address(address: &Address) -> String {
    let name = address
        .name
        .map(|n| decode_mime_header(&String::from_utf8_lossy(n)))
        .filter(|n| !n.trim().is_empty());
    let mailbox = address
        .mailbox
        .map(|m| String::from_utf8_lossy(m).to_string());
    let host = address.host.map(|h| String::from_utf8_lossy(h).to_string());
    let email = match (mailbox, host) {
        (Some(m), Some(h)) => format!("{m}@{h}"),
        (Some(m), None) => m,
        _ => String::new(),
    };
    match name {
        Some(n) if !email.is_empty() => format!("{n} <{email}>"),
        Some(n) => n,
        None => email,
    }
}

/// Decodes RFC 2047 encoded-words (`=?UTF-8?B?...?=` / `=?UTF-8?Q?...?=`)
/// that IMAP servers leave untouched in ENVELOPE subject/name fields. Only
/// handles the two standard encodings actually seen in the wild, and doesn't
/// suppress whitespace between adjacent encoded words the way the RFC
/// technically requires — close enough for a context blurb, not a MIME
/// library.
fn decode_mime_header(raw: &str) -> String {
    let mut result = String::new();
    let mut remaining = raw;
    while let Some(start) = remaining.find("=?") {
        result.push_str(&remaining[..start]);
        let tail = &remaining[start + 2..];
        let mut parts = tail.splitn(3, '?');
        let (Some(_charset), Some(encoding), Some(rest_after_encoding)) =
            (parts.next(), parts.next(), parts.next())
        else {
            result.push_str("=?");
            remaining = tail;
            continue;
        };
        let Some(end) = rest_after_encoding.find("?=") else {
            result.push_str("=?");
            remaining = tail;
            continue;
        };
        let encoded_text = &rest_after_encoding[..end];
        let decoded = match encoding {
            "B" | "b" => base64::engine::general_purpose::STANDARD
                .decode(encoded_text)
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok()),
            "Q" | "q" => Some(decode_quoted_printable_word(encoded_text)),
            _ => None,
        };
        remaining = &rest_after_encoding[end + 2..];
        if let Some(text) = decoded {
            result.push_str(&text);
        }
    }
    result.push_str(remaining);
    result.trim().to_string()
}

fn decode_quoted_printable_word(text: &str) -> String {
    let normalized = text.replace('_', " ");
    let chars: Vec<char> = normalized.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '=' && i + 2 < chars.len() {
            let hex: String = chars[i + 1..i + 3].iter().collect();
            if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        let mut buf = [0u8; 4];
        let encoded = chars[i].encode_utf8(&mut buf);
        out.extend_from_slice(encoded.as_bytes());
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_mime_header_passes_plain_ascii_through_unchanged() {
        assert_eq!(decode_mime_header("Weekly newsletter"), "Weekly newsletter");
    }

    #[test]
    fn decode_mime_header_decodes_base64_encoded_word() {
        // "Café" in UTF-8, base64-encoded — the standard =?charset?B?...?= form.
        assert_eq!(decode_mime_header("=?UTF-8?B?Q2Fmw6k=?="), "Café");
    }

    #[test]
    fn decode_mime_header_decodes_quoted_printable_encoded_word() {
        assert_eq!(decode_mime_header("=?UTF-8?Q?Caf=C3=A9?="), "Café");
    }

    #[test]
    fn decode_mime_header_handles_mixed_plain_and_encoded_segments() {
        assert_eq!(
            decode_mime_header("Re: =?UTF-8?B?Q2Fmw6k=?= order"),
            "Re: Café order"
        );
    }
}
