//! Signing in to an outside account: Google, Microsoft 365, Notion, Dropbox, GitHub.
//!
//! The first four go the same way (`start`): the browser opens the provider's page, the
//! provider sends the browser back to a local address with a code, and the code is traded for
//! tokens. A `BrowserSignIn` holds only what differs. GitHub shows a code to type instead, and
//! shares the status and the requests.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use reqwest::blocking::{Client, RequestBuilder, Response};
use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::db::Db;

/// An account's name, and the details of its own that the sign-in status shows.
pub struct Account {
    pub name: &'static str,
    pub shows: &'static [&'static str],
}

pub const GOOGLE: Account = Account { name: "Google", shows: &["auth_url", "redirect_uri", "account_email"] };
pub const MICROSOFT_365: Account = Account { name: "Microsoft 365", shows: &["auth_url", "redirect_uri", "account_email"] };
pub const NOTION: Account =
    Account { name: "Notion", shows: &["auth_url", "redirect_uri", "account_name", "workspace_name"] };
pub const DROPBOX: Account =
    Account { name: "Dropbox", shows: &["auth_url", "redirect_uri", "account_email", "account_name"] };
pub const GITHUB: Account =
    Account { name: "GitHub", shows: &["verification_uri", "user_code", "auth_url", "account_login"] };

pub type Details = Vec<(&'static str, Option<String>)>;

struct Flow {
    stage: &'static str,
    started_at: i64,
    error: Option<String>,
    details: Map<String, Value>,
}

/// The sign-in under way (or just finished) for each account.
static FLOWS: Mutex<BTreeMap<&'static str, Flow>> = Mutex::new(BTreeMap::new());

fn flows() -> MutexGuard<'static, BTreeMap<&'static str, Flow>> {
    FLOWS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Serialize, Clone)]
pub struct Status {
    active: bool,
    stage: &'static str,
    error: Option<String>,
    started_at: Option<i64>,
    #[serde(flatten)]
    details: Map<String, Value>,
}

/// What the interface gets back when a sign-in starts.
#[derive(Serialize, Clone)]
pub struct Started {
    expires_in_seconds: u64,
    browser_opened: bool,
    browser_open_error: Option<String>,
    #[serde(flatten)]
    links: Map<String, Value>,
}

fn as_map(details: Details) -> Map<String, Value> {
    details.into_iter().map(|(key, value)| (key.to_string(), value.into())).collect()
}

pub fn status(account: &Account) -> Status {
    let flows = flows();
    let flow = flows.get(account.name);
    let detail = |key: &&str| (key.to_string(), flow.and_then(|f| f.details.get(*key)).cloned().unwrap_or_default());
    let stage = flow.map_or("idle", |f| f.stage);
    Status {
        active: matches!(stage, "pending" | "waiting-for-browser" | "waiting-for-approval" | "polling"),
        stage,
        error: flow.and_then(|f| f.error.clone()),
        started_at: flow.map(|f| f.started_at),
        details: account.shows.iter().map(detail).collect(),
    }
}

pub fn clear(account: &Account) -> Status {
    flows().remove(account.name);
    status(account)
}

pub fn set_stage(account: &Account, stage: &'static str) {
    if let Some(flow) = flows().get_mut(account.name) {
        flow.stage = stage;
    }
}

/// The end of a sign-in: who signed in, or why it failed. One cleared meanwhile stays cleared.
pub fn finish(account: &Account, outcome: Result<Details, String>) {
    let mut flows = flows();
    let Some(flow) = flows.get_mut(account.name) else { return };
    match outcome {
        Ok(details) => {
            flow.stage = "completed";
            flow.error = None;
            flow.details.extend(as_map(details));
        }
        Err(error) => {
            flow.stage = "error";
            flow.error = Some(error);
        }
    }
}

/// Opens the provider's page (`auth_url` in `links`) and records that a sign-in is under way.
pub fn open_page(account: &Account, links: Details, expires_in_seconds: u64, open: fn(&str) -> Result<(), String>) -> Started {
    let links = as_map(links);
    let browser_open_error = open(links["auth_url"].as_str().unwrap_or_default()).err();
    let flow = Flow {
        stage: "waiting-for-browser",
        started_at: time::OffsetDateTime::now_utc().unix_timestamp(),
        error: None,
        details: links.clone(),
    };
    flows().insert(account.name, flow);
    Started { expires_in_seconds, browser_opened: browser_open_error.is_none(), browser_open_error, links }
}

/// Where a request to a provider failed, so the browser page can say it plainly.
pub enum Failed {
    Send(String),
    Read(String),
    Refused(String),
    Parse(String),
}

impl From<Failed> for String {
    fn from(failed: Failed) -> String {
        match failed {
            Failed::Send(error) | Failed::Read(error) | Failed::Refused(error) | Failed::Parse(error) => error,
        }
    }
}

/// Sends a request and reads its JSON. `action` ("Google token exchange") and `reply` ("Google
/// token response") name it in the errors.
pub fn json_reply(request: RequestBuilder, action: &str, reply: &str) -> Result<Value, Failed> {
    json_of(send(request, action)?, action, reply)
}

fn send(request: RequestBuilder, action: &str) -> Result<Response, Failed> {
    request
        .header(reqwest::header::USER_AGENT, crate::browser::USER_AGENT_BROWSER)
        .send()
        .map_err(|e| Failed::Send(format!("{action} failed: {e}")))
}

/// The text of a reply that isn't an error.
fn text_of(response: Response, action: &str, reply: &str) -> Result<String, Failed> {
    let status = response.status();
    let body = response.text().map_err(|e| Failed::Read(format!("Failed to read {reply}: {e}")))?;
    if !status.is_success() {
        let summary = crate::commands::extract_google_api_error_summary(&body);
        return Err(Failed::Refused(format!("{action} failed ({}): {summary}", status.as_u16())));
    }
    Ok(body)
}

pub fn json_of(response: Response, action: &str, reply: &str) -> Result<Value, Failed> {
    serde_json::from_str(&text_of(response, action, reply)?)
        .map_err(|e| Failed::Parse(format!("Failed to parse {reply}: {e}")))
}

/// `json_reply` for a reply that is read some other way.
pub fn text_reply(request: RequestBuilder, action: &str, reply: &str) -> Result<String, Failed> {
    text_of(send(request, action)?, action, reply)
}

/// Sends a request with the saved token. If the token is refused: with a refreshed one, once.
pub fn send_refreshing(
    service: &str,
    token: &str,
    refresh: impl FnOnce() -> Result<String, String>,
    request: impl Fn(&str) -> RequestBuilder,
) -> Result<Response, String> {
    let first = send(request(token), &format!("{service} request"))?;
    if first.status() != reqwest::StatusCode::UNAUTHORIZED {
        return Ok(first);
    }
    let refreshed = refresh()?;
    request(&refreshed)
        .header(reqwest::header::USER_AGENT, crate::browser::USER_AGENT_BROWSER)
        .send()
        .map_err(|e| format!("{service} request failed after token refresh: {e}"))
}

/// The saved token, or a refreshed one when it is gone and there is what it takes to refresh it.
pub fn token_or_refresh(
    saved: Option<String>,
    can_refresh: bool,
    refresh: impl FnOnce() -> Result<String, String>,
    not_connected: &str,
) -> Result<String, String> {
    match saved {
        Some(token) => Ok(token),
        None if can_refresh => refresh(),
        None => Err(not_connected.to_string()),
    }
}

/// A text field of a reply, trimmed; None when it is missing or empty.
pub fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
}

/// What differs between the accounts that sign in through the browser.
pub struct BrowserSignIn {
    pub account: &'static Account,
    /// Who answers, in the page the browser ends on ("Microsoft rejected...").
    pub company: &'static str,
    /// What gets connected: an account, or Notion's workspace.
    pub connects: &'static str,
    /// What the errors call the way back from the browser.
    pub callback: &'static str,
    pub redirect_host: &'static str,
    /// 0 takes any free port.
    pub redirect_port: u16,
    pub authorize_url: String,
    pub client_id: String,
    /// Added to the address after client_id, redirect_uri and response_type.
    pub params: Vec<(&'static str, String)>,
    pub state: String,
    /// How a setting is saved: Google's tokens are sealed first.
    pub save: fn(&Db, &str, Option<&str>) -> Result<(), String>,
}

/// What a finished sign-in saves and shows.
pub struct SignedIn {
    pub settings: Details,
    pub shown: Details,
    /// "GreenCube is now connected to ..."
    pub connected_to: String,
}

/// What the browser page says, and the error the app shows.
struct Refusal {
    page: String,
    error: String,
}

fn refusal(page: impl Into<String>, error: impl Into<String>) -> Refusal {
    Refusal { page: page.into(), error: error.into() }
}

/// Starts a browser sign-in and finishes it on its own thread. `token_request` trades the code
/// (and the redirect address) for tokens; `signed_in` reads them; `after` runs at the very end.
pub fn start(
    sign_in: BrowserSignIn,
    db: Arc<Mutex<Db>>,
    open: fn(&str) -> Result<(), String>,
    token_request: impl FnOnce(&Client, &str, &str) -> RequestBuilder + Send + 'static,
    signed_in: impl FnOnce(&Value, String) -> SignedIn + Send + 'static,
    after: impl FnOnce() + Send + 'static,
) -> Result<Started, String> {
    let (name, callback) = (sign_in.account.name, sign_in.callback);
    let listener = TcpListener::bind(("127.0.0.1", sign_in.redirect_port))
        .map_err(|e| format!("Failed to start {callback} listener: {e}"))?;
    let port = listener.local_addr().map_err(|e| format!("Failed to read {callback} listener address: {e}"))?.port();
    let redirect_uri = format!("http://{}:{port}/oauth2callback", sign_in.redirect_host);
    let mut auth_url =
        reqwest::Url::parse(&sign_in.authorize_url).map_err(|e| format!("Failed to build {name} auth URL: {e}"))?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", &sign_in.client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .extend_pairs(&sign_in.params);
    let links = vec![("auth_url", Some(auth_url.to_string())), ("redirect_uri", Some(redirect_uri.clone()))];
    let started = open_page(sign_in.account, links, 300, open);

    std::thread::spawn(move || {
        set_stage(sign_in.account, "pending");
        let outcome = wait_for_browser(&listener, callback).and_then(|(mut stream, request)| {
            let outcome = code_in(&request, &sign_in)
                .and_then(|code| connect(&sign_in, &db, &code, &redirect_uri, token_request, signed_in));
            let page = match &outcome {
                Ok(done) => format!("GreenCube is now connected to {}.", done.connected_to),
                Err(refused) => refused.page.clone(),
            };
            write_page(&mut stream, name, outcome.is_ok(), &page);
            outcome.map(|done| done.shown).map_err(|refused| refused.error)
        });
        finish(sign_in.account, outcome);
        after();
    });
    Ok(started)
}

fn wait_for_browser(listener: &TcpListener, callback: &str) -> Result<(TcpStream, String), String> {
    let (mut stream, _) = listener.accept().map_err(|e| format!("{callback} listener failed: {e}"))?;
    let mut buffer = [0u8; 4096];
    let read = stream.read(&mut buffer).map_err(|e| format!("Failed to read {callback}: {e}"))?;
    Ok((stream, String::from_utf8_lossy(&buffer[..read]).into_owned()))
}

/// The code in the address the provider sent the browser back to.
fn code_in(request: &str, sign_in: &BrowserSignIn) -> Result<String, Refusal> {
    let BrowserSignIn { account: Account { name, .. }, company, connects, callback, .. } = sign_in;
    let path = request.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/");
    let url = reqwest::Url::parse(&format!("http://127.0.0.1{path}")).map_err(|e| {
        refusal(format!("GreenCube could not parse the {name} sign-in callback."), format!("Failed to parse {callback} URL: {e}"))
    })?;
    let mut query: HashMap<_, _> = url.query_pairs().into_owned().collect();
    if let Some(error) = query.get("error") {
        return Err(refusal(
            format!("{company} returned an authorization error. GreenCube did not connect the {connects}."),
            format!("{name} authorization error: {error}"),
        ));
    }
    if query.get("state") != Some(&sign_in.state) {
        return Err(refusal(
            "GreenCube rejected the callback because the OAuth state did not match.",
            format!("{name} OAuth state mismatch"),
        ));
    }
    query.remove("code").ok_or_else(|| {
        refusal(
            format!("{company} did not return an authorization code to GreenCube."),
            format!("{name} OAuth callback did not include a code"),
        )
    })
}

/// Trades the code for tokens and saves them.
fn connect(
    sign_in: &BrowserSignIn,
    db: &Mutex<Db>,
    code: &str,
    redirect_uri: &str,
    token_request: impl FnOnce(&Client, &str, &str) -> RequestBuilder,
    signed_in: impl FnOnce(&Value, String) -> SignedIn,
) -> Result<SignedIn, Refusal> {
    let (name, company) = (sign_in.account.name, sign_in.company);
    let client = crate::browser::make_http_client(12)
        .map_err(|e| refusal("GreenCube could not create the HTTP client needed to finish sign-in.", e))?;
    let request = token_request(&client, code, redirect_uri);
    let tokens = json_reply(request, &format!("{name} token exchange"), &format!("{name} token response")).map_err(|failed| {
        let page = match failed {
            Failed::Send(_) => format!("GreenCube could not exchange the {name} authorization code for tokens."),
            Failed::Read(_) => format!("GreenCube could not read the {name} token response."),
            Failed::Refused(_) => format!("{company} rejected the token exchange. GreenCube did not save any credentials."),
            Failed::Parse(_) => format!("GreenCube could not parse the {name} token response."),
        };
        refusal(page, failed)
    })?;
    let access_token = text(&tokens["access_token"]).ok_or_else(|| {
        refusal(
            format!("{company} did not return an access token to GreenCube."),
            format!("{name} token response did not include an access token"),
        )
    })?;
    let done = signed_in(&tokens, access_token);
    let db = db.lock().map_err(|e| {
        refusal(format!("GreenCube connected to {name} but could not save the credentials locally."), format!("DB lock error: {e}"))
    })?;
    for (key, value) in &done.settings {
        (sign_in.save)(&db, key, value.as_deref()).map_err(|e| {
            refusal(format!("GreenCube finished {name} sign-in but failed while storing the credentials."), e)
        })?;
    }
    Ok(done)
}

/// The page the browser ends on.
fn write_page(stream: &mut TcpStream, provider: &str, ok: bool, detail: &str) {
    let (title, mouth, next) = if ok {
        (format!("{provider} is connected"), "M91,46 q4,3.5 8,0", "You can close this page and go back to GreenCube.")
    } else {
        (format!("{provider} is not connected"), "M92,49 q3,-2.2 6,0", "Close this page, go back to GreenCube and press Connect again.")
    };
    // The account's name comes from outside, so it goes in last and as plain text.
    let detail = detail.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let body = include_str!("signed_in_page.html")
        .replace("{title}", &title)
        .replace("{mouth}", mouth)
        .replace("{next}", next)
        .replace("{detail}", &detail);
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// A long random text nobody can guess (PKCE verifier, or the state of a sign-in).
pub fn random_verifier(prefix: &str) -> String {
    let mut verifier = prefix.to_string();
    while verifier.len() < 64 {
        verifier.push_str(&uuid::Uuid::new_v4().simple().to_string());
    }
    verifier
}

/// The challenge that goes out in the browser URL, as SHA-256 rather than the
/// verifier itself.
///
/// PKCE exists to stop anyone who intercepts the authorization code from
/// trading it for the person's mail and calendar. With `plain` the challenge
/// IS the verifier, so whoever sees the browser request (another app on the
/// machine watching the loopback URL, a logging browser extension, the
/// person's own history) has both halves and PKCE protects nothing. S256
/// sends only the hash, and both Google and Microsoft prefer it.
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST: Account = Account { name: "Test", shows: &["auth_url", "redirect_uri", "account_email"] };

    fn sign_in(authorize_url: &str) -> BrowserSignIn {
        BrowserSignIn {
            account: &TEST,
            company: "Test",
            connects: "account",
            callback: "OAuth callback",
            redirect_host: "127.0.0.1",
            redirect_port: 0,
            authorize_url: authorize_url.to_string(),
            client_id: "id".to_string(),
            params: vec![("state", "right".to_string())],
            state: "right".to_string(),
            save: |db, key, value| db.set_app_setting_value(key, value).map_err(|e| e.to_string()),
        }
    }

    /// Answers one request with `reply`, as a provider's token address would.
    fn token_server(reply: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/token", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 4096]);
            let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
            // Closing with part of the request unread would cut the reply off.
            let _ = std::io::copy(&mut stream, &mut std::io::sink());
        });
        address
    }

    /// One whole sign-in: the browser comes back with `query`. Returns the page and the status.
    fn go_through(query: &str, reply: &'static str) -> (String, Value, Arc<Mutex<Db>>) {
        let dir = std::env::temp_dir().join(format!("gc-oauth-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Arc::new(Mutex::new(Db::open(&dir.join("conversations.db")).unwrap()));
        let token_url = token_server(reply);
        let (tx, rx) = std::sync::mpsc::channel();
        let started = start(
            sign_in("https://example.com/sign-in"),
            db.clone(),
            |_| Ok(()),
            move |client, code, redirect_uri| client.post(token_url).form(&[("code", code), ("redirect_uri", redirect_uri)]),
            |_, access_token| SignedIn {
                settings: vec![("test.access_token", Some(access_token))],
                shown: vec![("account_email", Some("me@example.com".to_string()))],
                connected_to: "me@example.com".to_string(),
            },
            move || tx.send(()).unwrap(),
        )
        .unwrap();
        let redirect = reqwest::Url::parse(started.links["redirect_uri"].as_str().unwrap()).unwrap();
        let mut browser = TcpStream::connect(("127.0.0.1", redirect.port().unwrap())).unwrap();
        // In one piece, as browsers send it: the listener reads once.
        browser.write_all(format!("GET /oauth2callback?{query} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
        let mut page = String::new();
        browser.read_to_string(&mut page).unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
        (page, serde_json::to_value(status(&TEST)).unwrap(), db)
    }

    /// One test, because every sign-in here shares the one "Test" account.
    #[test]
    fn a_browser_sign_in_saves_the_token_only_when_everything_is_right() {
        let saved = |db: &Mutex<Db>| db.lock().unwrap().get_app_setting_value("test.access_token").unwrap();

        let (page, status, db) = go_through("code=c&state=right", r#"{"access_token":" token "}"#);
        assert!(page.contains("Test is connected") && page.contains("now connected to me@example.com."));
        assert_eq!((&status["stage"], &status["active"]), (&"completed".into(), &false.into()));
        assert_eq!(status["account_email"], "me@example.com");
        assert_eq!(saved(&db).as_deref(), Some("token"));

        let (page, status, db) = go_through("code=c&state=wrong", r#"{"access_token":"token"}"#);
        assert!(page.contains("Test is not connected"));
        assert_eq!((&status["stage"], &status["error"]), (&"error".into(), &"Test OAuth state mismatch".into()));
        assert_eq!(saved(&db), None);

        let (_, status, db) = go_through("code=c&state=right", "{}");
        assert_eq!(status["error"], "Test token response did not include an access token");
        assert_eq!(saved(&db), None);

        // The interface tells "nothing yet" from the names being there and empty.
        let idle = serde_json::to_value(clear(&TEST)).unwrap();
        assert_eq!(idle, serde_json::json!({"active": false, "stage": "idle", "error": null, "started_at": null,
            "auth_url": null, "redirect_uri": null, "account_email": null}));
    }
}
