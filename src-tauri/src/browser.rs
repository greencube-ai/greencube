use std::{
    io::Read,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs},
    time::Duration,
};

use reqwest::blocking::Client;
use scraper::{ElementRef, Html, Selector};

const PAGE_TIMEOUT_SECS: u64 = 8;
const SEARCH_TIMEOUT_SECS: u64 = 3;
const MAX_PAGE_TEXT_CHARS: usize = 8_000;
const MAX_LINKS: usize = 24;
const MAX_LABEL_CHARS: usize = 120;
// Modern news pages are mostly script: CNN's technology page was 4.6 MB and
// was refused outright at the old 2 MB limit, so its articles were never read
// (2026-09-28). Pages are now read up to this much, and a bigger one is cut
// here rather than refused; the text sits between the scripts.
const MAX_PAGE_BODY_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SEARCH_BODY_BYTES: u64 = 4 * 1024 * 1024;

/// How GreenCube names itself to public data services (Wikipedia, Wikidata,
/// Open-Meteo...): the app, a site and a contact, as Wikimedia's rules ask.
/// Nothing about the person. Unnamed callers are throttled far sooner:
/// "GreenCube/1.0" got Wikipedia's "429 Too Many Requests" (2026-10-04).
pub const USER_AGENT_APP: &str =
    concat!("GreenCube/", env!("CARGO_PKG_VERSION"), " (https://greencube.app; support@greencube.app)");

pub const USER_AGENT_BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
     AppleWebKit/537.36 (KHTML, like Gecko) \
     Chrome/136.0.0.0 Safari/537.36";

// ── Public types ─────────────────────────────────────────────────────────────

pub struct PageSnapshot {
    pub requested_url: String,
    pub final_url: String,
    pub title: String,
    pub text: String,
    pub links: Vec<PageLink>,
    /// Size of the page as downloaded. A big page with little text is one
    /// whose content is built by script after loading (fixture lists,
    /// schedules), which only a real browser engine shows.
    pub html_bytes: usize,
}

pub struct PageLink {
    pub label: String,
    pub href: String,
}

// ── HTTP client ───────────────────────────────────────────────────────────────

pub fn make_http_client(timeout_secs: u64) -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))
}

pub fn page_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(PAGE_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 10 {
                return attempt.error("too many redirects");
            }
            match validate_public_http_url(attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(error) => attempt.error(error),
            }
        }))
        .build()
        .map_err(|e| format!("Failed to create HTTP client: {e}"))
}

pub fn search_client() -> Result<Client, String> {
    make_http_client(SEARCH_TIMEOUT_SECS)
}

// ── Page fetching ─────────────────────────────────────────────────────────────

/// A page's bytes as text in the character set it declares (the Content-Type header, else a
/// `<meta charset>` near the top), Windows-1252 when it declares none and is not UTF-8. Read
/// as UTF-8 always, a Latin-1 town-hall page lost its accents: "Ciudad Conjunto
/// Histrico-Artstico" became a deck source title (online decks, 18 Nov).
pub fn decode_page(body: &[u8], content_type: Option<&str>) -> String {
    if let Ok(text) = std::str::from_utf8(body) {
        return text.to_string();
    }
    let label_after = |text: &str| -> Option<String> {
        let at = text.find("charset=")?;
        let rest = text[at + "charset=".len()..].trim_start_matches(['"', '\'']);
        let label: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        (!label.is_empty()).then_some(label)
    };
    let head: String = body.iter().take(4096).map(|&b| if b.is_ascii() { (b as char).to_ascii_lowercase() } else { ' ' }).collect();
    let label = content_type.map(str::to_ascii_lowercase).and_then(|c| label_after(&c)).or_else(|| label_after(&head));
    let encoding = label.and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes())).filter(|e| *e != encoding_rs::UTF_8).unwrap_or(encoding_rs::WINDOWS_1252);
    encoding.decode(body).0.into_owned()
}

pub fn fetch_page(url: &str) -> Result<PageSnapshot, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("URL cannot be empty".to_string());
    }
    let requested =
        reqwest::Url::parse(trimmed).map_err(|error| format!("Invalid page URL: {error}"))?;
    validate_public_http_url(&requested)?;
    let client = page_client()?;

    let response = client
        .get(requested.clone())
        .header(reqwest::header::USER_AGENT, USER_AGENT_BROWSER)
        .send()
        .map_err(|e| format!("Failed to fetch page: {}", e.without_url()))?;

    if !response.status().is_success() {
        return Err(format!(
            "Page returned an unsuccessful response (HTTP {})",
            response.status()
        ));
    }
    if let Some(content_type) = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
    {
        let content_type = content_type.to_ascii_lowercase();
        if !content_type.starts_with("text/")
            && !content_type.starts_with("application/xhtml+xml")
            && !content_type.starts_with("application/xml")
        {
            return Err(format!(
                "Page returned unsupported content type: {content_type}"
            ));
        }
    }
    let final_url = response.url().to_string();
    let declared = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).map(str::to_string);
    let mut body = Vec::new();
    response
        .take(MAX_PAGE_BODY_BYTES)
        .read_to_end(&mut body)
        .map_err(|e| format!("Failed to read response body: {e}"))?;
    let html_bytes = body.len();
    let html = decode_page(&body, declared.as_deref());

    let doc = Html::parse_document(&html);
    let base = reqwest::Url::parse(&final_url).ok();

    Ok(PageSnapshot {
        requested_url: requested.to_string(),
        final_url,
        title: extract_title_doc(&doc),
        text: extract_main_text_doc(&doc),
        links: base
            .as_ref()
            .map(|b| extract_links_doc(&doc, b))
            .unwrap_or_default(),
        html_bytes,
    })
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !matches!(
        (a, b, c),
        (0, _, _)
            | (10, _, _)
            | (100, 64..=127, _)
            | (127, _, _)
            | (169, 254, _)
            | (172, 16..=31, _)
            | (192, 0, 0)
            | (192, 0, 2)
            | (192, 88, 99)
            | (192, 168, _)
            | (198, 18..=19, _)
            | (198, 51, 100)
            | (203, 0, 113)
            | (224..=255, _, _)
    )
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return false;
    }
    let segments = ip.segments();
    if segments[0] & 0xfe00 == 0xfc00 // unique-local fc00::/7
        || segments[0] & 0xffc0 == 0xfe80 // link-local fe80::/10
        || (segments[0] == 0x2001 && segments[1] == 0x0db8)
    // documentation
    {
        return false;
    }
    ip.to_ipv4_mapped().map(is_public_ipv4).unwrap_or(true)
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_ipv4(ip),
        IpAddr::V6(ip) => is_public_ipv6(ip),
    }
}

/// Reject URLs that could make automatic result fetching reach the user's PC,
/// LAN, or a cloud metadata endpoint. This is intentionally stricter than the
/// normal integration HTTP client because page URLs originate in search data.
pub fn validate_public_http_url(url: &reqwest::Url) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Only public HTTP(S) pages can be fetched".to_string());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Page URLs cannot contain credentials".to_string());
    }

    let host = url
        .host_str()
        .map(|host| host.trim_end_matches('.').to_ascii_lowercase())
        .filter(|host| !host.is_empty())
        .ok_or_else(|| "Page URL has no host".to_string())?;
    if let Ok(ip) = host.parse::<IpAddr>() {
        return if is_public_ip(ip) {
            Ok(())
        } else {
            Err("Local and private IP addresses cannot be fetched from search results".to_string())
        };
    }
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || !host.contains('.')
    {
        return Err("Local and private hosts cannot be fetched from search results".to_string());
    }

    let port = url.port_or_known_default().unwrap_or(443);
    let resolved = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|error| format!("Could not resolve page host: {error}"))?
        .map(|address| address.ip())
        .collect::<Vec<_>>();
    if resolved.is_empty() {
        return Err("Page host did not resolve to an address".to_string());
    }
    if resolved.iter().any(|ip| !is_public_ip(*ip)) {
        return Err("Page host resolved to a local or private address".to_string());
    }
    Ok(())
}

/// Fetch a URL and return (final_url, html_body). Used by the search pipeline.
pub fn fetch_raw_page(
    client: &Client,
    url: &str,
    user_agent: &str,
) -> Result<(String, String), String> {
    let response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, user_agent)
        .header(reqwest::header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
        .header(
            reqwest::header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .send()
        // without_url: reqwest prints the full URL in its errors, and a search
        // URL carries the person's question as `?q=…`. These errors reach the
        // logs, which Settings promises never hold what anyone typed.
        .map_err(|e| format!("Failed to fetch page: {}", e.without_url()))?;

    read_limited_response(response, MAX_SEARCH_BODY_BYTES)
}

/// POST a form to a search endpoint and return (final_url, html_body).
/// DDG HTML endpoints (`html.duckduckgo.com/html/`, `lite.duckduckgo.com/lite/`)
/// are designed for POST and bypass bot detection much more reliably than GET.
pub fn post_form_page(
    client: &Client,
    url: &str,
    user_agent: &str,
    form: &[(&str, &str)],
) -> Result<(String, String), String> {
    let response = client
        .post(url)
        .header(reqwest::header::USER_AGENT, user_agent)
        .header(reqwest::header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
        .header(
            reqwest::header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .header(reqwest::header::ORIGIN, "https://duckduckgo.com")
        .header(reqwest::header::REFERER, "https://duckduckgo.com/")
        .form(form)
        .send()
        .map_err(|e| format!("Failed to POST search form: {}", e.without_url()))?;

    read_limited_response(response, MAX_SEARCH_BODY_BYTES)
}

fn read_limited_response(
    response: reqwest::blocking::Response,
    max_bytes: u64,
) -> Result<(String, String), String> {
    let status = response.status();
    let final_url = response.url().to_string();
    if !status.is_success() {
        return Err(format!("Provider returned HTTP {status}"));
    }
    if response.content_length().is_some_and(|len| len > max_bytes) {
        return Err("Provider response was too large".to_string());
    }
    let mut body = Vec::new();
    response
        .take(max_bytes + 1)
        .read_to_end(&mut body)
        .map_err(|e| format!("Failed to read response body: {e}"))?;
    if body.len() as u64 > max_bytes {
        return Err("Provider response was too large".to_string());
    }
    Ok((final_url, String::from_utf8_lossy(&body).into_owned()))
}

// ── HTML extraction ───────────────────────────────────────────────────────────

pub fn extract_title(html: &str) -> String {
    extract_title_doc(&Html::parse_document(html))
}

pub fn extract_text(html: &str) -> String {
    extract_main_text_doc(&Html::parse_document(html))
}

pub fn extract_links(html: &str, base: &reqwest::Url) -> Vec<PageLink> {
    extract_links_doc(&Html::parse_document(html), base)
}

// ── Internal doc-level helpers ────────────────────────────────────────────────

fn extract_title_doc(doc: &Html) -> String {
    let sel = Selector::parse("title").unwrap();
    doc.select(&sel)
        .next()
        .map(|el| el.text().collect::<String>().trim().to_string())
        .unwrap_or_default()
}

fn extract_main_text_doc(doc: &Html) -> String {
    // Try content zones in priority order; first one with enough text wins.
    for selector_str in [
        "article",
        "main",
        "[role='main']",
        ".post-content",
        ".entry-content",
        ".article-body",
        ".content",
        "body",
    ] {
        let Ok(sel) = Selector::parse(selector_str) else {
            continue;
        };
        if let Some(el) = doc.select(&sel).next() {
            let text = element_clean_text(&el);
            if text.len() >= 200 {
                return truncate_chars(text, MAX_PAGE_TEXT_CHARS);
            }
        }
    }
    String::new()
}

fn extract_links_doc(doc: &Html, base: &reqwest::Url) -> Vec<PageLink> {
    let sel = Selector::parse("a[href]").unwrap();
    let mut links = Vec::new();

    for el in doc.select(&sel) {
        if links.len() >= MAX_LINKS {
            break;
        }
        let href_raw = el.value().attr("href").unwrap_or("").trim().to_string();
        if href_raw.is_empty() {
            continue;
        }
        let href = match base.join(&href_raw) {
            Ok(u) => u.to_string(),
            Err(_) => href_raw,
        };
        let label_raw: String = el
            .text()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let label = if label_raw.is_empty() {
            href.clone()
        } else {
            truncate_chars(label_raw, MAX_LABEL_CHARS)
        };
        links.push(PageLink { label, href });
    }

    links
}

// ── Search result extraction ──────────────────────────────────────────────────

pub struct SearchItem {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

/// Extract DuckDuckGo HTML/lite search results.
/// Handles both `html.duckduckgo.com/html/` (div-based) and
/// `lite.duckduckgo.com/lite/` (table/`result-link` based) formats.
pub fn extract_search_results_ddg(
    html: &str,
    base_url: &reqwest::Url,
    limit: usize,
) -> Vec<SearchItem> {
    let doc = Html::parse_document(html);
    let limit = limit.min(10);
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();

    // DDG HTML format: result containers with a title and snippet inside.
    let container_sel = Selector::parse(".result, .results_links, .web-result").unwrap();
    let title_sel = Selector::parse("a.result__a, a.result-link, h2 a").unwrap();
    let snippet_sel =
        Selector::parse(".result__snippet, .result-snippet, td.result-snippet, a.result__snippet")
            .unwrap();

    for container in doc.select(&container_sel) {
        if results.len() >= limit {
            break;
        }
        let Some(title_el) = container.select(&title_sel).next() else {
            continue;
        };
        let title = title_el
            .text()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if title.is_empty() {
            continue;
        }
        let raw_href = title_el
            .value()
            .attr("href")
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(url) = resolve_and_normalize(&raw_href, base_url) else {
            continue;
        };
        if !seen.insert(url.clone()) {
            continue;
        }
        let snippet = container
            .select(&snippet_sel)
            .next()
            .map(|el| element_clean_text(&el))
            .map(|t| truncate_chars(t, 280))
            .unwrap_or_default();

        results.push(SearchItem {
            title: truncate_chars(title, 180),
            url,
            snippet,
        });
    }

    results
}

/// Extract Bing search results (`www.bing.com/search`).
pub fn extract_search_results_bing(
    html: &str,
    base_url: &reqwest::Url,
    limit: usize,
) -> Vec<SearchItem> {
    let doc = Html::parse_document(html);
    let limit = limit.min(10);
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let container_sel = Selector::parse("li.b_algo").unwrap();
    let title_sel = Selector::parse("h2 a, h3 a").unwrap();
    let snippet_sel = Selector::parse(".b_caption p, .b_caption, p").unwrap();

    for container in doc.select(&container_sel) {
        if results.len() >= limit {
            break;
        }
        let Some(title_el) = container.select(&title_sel).next() else {
            continue;
        };
        let title = title_el
            .text()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if title.is_empty() {
            continue;
        }
        let raw_href = title_el
            .value()
            .attr("href")
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(url) = resolve_and_normalize(&raw_href, base_url) else {
            continue;
        };
        if !seen.insert(url.clone()) {
            continue;
        }
        let snippet = container
            .select(&snippet_sel)
            .next()
            .map(|el| element_clean_text(&el))
            .map(|t| truncate_chars(t, 280))
            .unwrap_or_default();

        results.push(SearchItem {
            title: truncate_chars(title, 180),
            url,
            snippet,
        });
    }

    results
}

/// Extract Brave Search results (`search.brave.com/search`).
/// Uses stable attribute/class selectors: [data-type='web'] containers,
/// a.l1 for the result link, .search-snippet-title for title, .generic-snippet for description.
pub fn extract_search_results_brave(
    html: &str,
    base_url: &reqwest::Url,
    limit: usize,
) -> Vec<SearchItem> {
    let doc = Html::parse_document(html);
    let limit = limit.min(10);
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();

    // Each organic web result has data-type="web" — stable attribute, never changes with builds.
    let container_sel = Selector::parse("[data-type='web']").unwrap();
    // a.l1 is the result link (l1 is a stable class, not a Svelte hash).
    let link_sel = Selector::parse("a.l1").unwrap();
    // .search-snippet-title is defined in the CSS as a stable class.
    let title_sel = Selector::parse(".search-snippet-title").unwrap();
    // .generic-snippet holds the description text.
    let desc_sel = Selector::parse(".generic-snippet").unwrap();

    for container in doc.select(&container_sel) {
        if results.len() >= limit {
            break;
        }
        let Some(link_el) = container.select(&link_sel).next() else {
            continue;
        };
        let raw_href = link_el
            .value()
            .attr("href")
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(url) = resolve_and_normalize(&raw_href, base_url) else {
            continue;
        };
        if !seen.insert(url.clone()) {
            continue;
        }
        let title = container
            .select(&title_sel)
            .next()
            .map(|el| element_clean_text(&el))
            .unwrap_or_else(|| {
                link_el
                    .text()
                    .map(|t| t.trim())
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            });
        if title.is_empty() {
            continue;
        }
        let snippet = container
            .select(&desc_sel)
            .next()
            .map(|el| element_clean_text(&el))
            .map(|t| truncate_chars(t, 280))
            .unwrap_or_default();

        results.push(SearchItem {
            title: truncate_chars(title, 180),
            url,
            snippet,
        });
    }

    results
}

// ── Shared utilities ──────────────────────────────────────────────────────────

/// Extract Yahoo Search results (`search.yahoo.com/search`).
///
/// Yahoo is useful as an independent, no-key fallback when the primary HTML
/// engines rate-limit automated requests. Its result links use a tracking
/// redirect, which `resolve_and_normalize` unwraps before results leave the
/// search layer.
pub fn extract_search_results_yahoo(
    html: &str,
    base_url: &reqwest::Url,
    limit: usize,
) -> Vec<SearchItem> {
    let doc = Html::parse_document(html);
    let limit = limit.min(10);
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let container_sel = Selector::parse("div.algo").unwrap();
    let link_sel =
        Selector::parse(".compTitle > a[href], .compTitle a[data-matarget='algo'], h3 a[href]")
            .unwrap();
    let title_sel = Selector::parse(".compTitle h3, h3.title, h3").unwrap();
    let snippet_sel = Selector::parse(".compText p, .compText .lh-22, .compText").unwrap();

    for container in doc.select(&container_sel) {
        if results.len() >= limit {
            break;
        }
        let Some(link_el) = container.select(&link_sel).next() else {
            continue;
        };
        let raw_href = link_el.value().attr("href").unwrap_or("").trim();
        let Some(url) = resolve_and_normalize(raw_href, base_url) else {
            continue;
        };
        if !seen.insert(url.clone()) {
            continue;
        }

        let title = container
            .select(&title_sel)
            .next()
            .map(|el| element_clean_text(&el))
            .unwrap_or_else(|| element_clean_text(&link_el));
        if title.is_empty() {
            continue;
        }
        let snippet = container
            .select(&snippet_sel)
            .next()
            .map(|el| element_clean_text(&el))
            .map(|text| truncate_chars(text, 280))
            .unwrap_or_default();

        results.push(SearchItem {
            title: truncate_chars(title, 180),
            url,
            snippet,
        });
    }

    results
}

/// Collect all visible text from an element, skipping script/style/nav subtrees.
pub fn element_clean_text(element: &ElementRef) -> String {
    const NOISE: &[&str] = &[
        "script", "style", "noscript", "nav", "header", "footer", "aside",
        "math", // Wikipedia MathJax: skipping <math> elements prevents raw LaTeX ($\text{...}$) in output
    ];
    let mut parts = Vec::new();
    collect_text(element, NOISE, &mut parts);
    parts.join(" ")
}

fn collect_text(element: &ElementRef, noise: &[&str], out: &mut Vec<String>) {
    for child in element.children() {
        if let Some(child_el) = ElementRef::wrap(child) {
            if !noise.contains(&child_el.value().name()) {
                collect_text(&child_el, noise, out);
            }
        } else if let scraper::node::Node::Text(t) = child.value() {
            let s = t.trim();
            if !s.is_empty() {
                out.push(s.to_string());
            }
        }
    }
}

fn resolve_and_normalize(href: &str, base: &reqwest::Url) -> Option<String> {
    let joined = base.join(href.trim()).ok()?.to_string();

    // DuckDuckGo wraps real URLs in a redirect: /l/?uddg=<encoded_url>
    let parsed = reqwest::Url::parse(&joined).ok()?;
    if parsed
        .host_str()
        .unwrap_or_default()
        .contains("duckduckgo.com")
    {
        let target = parsed
            .query_pairs()
            .find_map(|(k, v)| (k == "uddg").then(|| v.into_owned()))?;
        let decoded = reqwest::Url::parse(&target).ok()?;
        let scheme = decoded.scheme();
        if scheme == "http" || scheme == "https" {
            return Some(decoded.to_string());
        }
        return None;
    }

    // Yahoo wraps organic links in an r.search.yahoo.com path containing
    // `/RU=<percent-encoded target>/RK=...`.
    if parsed
        .host_str()
        .is_some_and(|host| host.eq_ignore_ascii_case("r.search.yahoo.com"))
    {
        let encoded_target = parsed.path().split("/RU=").nth(1)?.split("/RK=").next()?;
        let target = percent_decode_utf8(encoded_target)?;
        let decoded = reqwest::Url::parse(&target).ok()?;
        if matches!(decoded.scheme(), "http" | "https") {
            return Some(decoded.to_string());
        }
        return None;
    }

    // Bing wraps organic links in bing.com/ck/a?...&u=a1<base64url target>.
    // Left wrapped, every page read hit Bing's JavaScript redirect instead of
    // the page, so lookups found links but "could not read any source" and
    // answered from the model's memory (seen 2026-09-19 on flights and
    // Starship). Unwrapped, the same page listed three times also collapses
    // to one.
    if parsed
        .host_str()
        .is_some_and(|host| host.eq_ignore_ascii_case("www.bing.com") || host.eq_ignore_ascii_case("bing.com"))
        && parsed.path().starts_with("/ck/a")
    {
        if let Some(target) = decode_bing_redirect_target(&parsed) {
            return Some(target);
        }
    }

    let scheme = parsed.scheme();
    if scheme == "http" || scheme == "https" {
        Some(joined)
    } else {
        None
    }
}

/// The real address inside a Bing click-tracking link: the `u` parameter is
/// "a1" followed by the target URL in URL-safe base64.
fn decode_bing_redirect_target(link: &reqwest::Url) -> Option<String> {
    use base64::Engine;
    let encoded = link
        .query_pairs()
        .find_map(|(key, value)| (key == "u").then(|| value.into_owned()))?;
    let payload = encoded.strip_prefix("a1")?.trim_end_matches('=');
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .ok()?;
    let target = reqwest::Url::parse(&String::from_utf8(bytes).ok()?).ok()?;
    matches!(target.scheme(), "http" | "https").then(|| target.to_string())
}

fn percent_decode_utf8(value: &str) -> Option<String> {
    fn hex_value(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }

    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = hex_value(*bytes.get(index + 1)?)?;
            let low = hex_value(*bytes.get(index + 2)?)?;
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

pub fn truncate_chars<S: Into<String>>(s: S, max: usize) -> String {
    let s = s.into();
    if s.chars().count() <= max {
        return s;
    }
    s.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::{extract_search_results_yahoo, is_public_ip, validate_public_http_url};
    use std::net::IpAddr;

    #[test]
    fn a_latin1_page_keeps_its_accents() {
        let title = "<title>Ciudad Conjunto Histórico-Artístico</title>";
        let latin1: Vec<u8> = title.chars().map(|c| c as u32 as u8).collect();
        assert_eq!(super::decode_page(&latin1, Some("text/html; charset=ISO-8859-1")), title);
        let with_meta: Vec<u8> = [b"<meta charset=\"iso-8859-1\">".to_vec(), latin1.clone()].concat();
        assert!(super::decode_page(&with_meta, None).contains("Histórico-Artístico"));
        assert!(super::decode_page(&latin1, None).contains("Histórico"), "no label: Windows-1252");
        assert_eq!(super::decode_page(title.as_bytes(), Some("text/html; charset=iso-8859-1")), title, "valid UTF-8 stays UTF-8");
    }

    /// Real links from a Bing results page (2026-09-19). Each must come back as
    /// the page itself, not as a bing.com redirect nothing can read.
    #[test]
    fn bing_click_tracking_links_resolve_to_the_real_page() {
        let base = reqwest::Url::parse("https://www.bing.com/search?q=starship").unwrap();
        let cases = [
            (
                "https://www.bing.com/ck/a?%21=&p=33cd&ptn=3&ver=2&hsh=4&fclid=27209dac&u=a1aHR0cHM6Ly93d3cuYmFzZW5vci5jb20vcGFnZXMvc3BhY2V4LXN0YXJzaGlwLXRyYWNrZXI&ntb=1",
                "https://www.basenor.com/pages/spacex-starship-tracker",
            ),
            (
                "https://www.bing.com/ck/a?%21=&p=0284&u=a1aHR0cHM6Ly9lbi53aWtpcGVkaWEub3JnL3dpa2kvRHVuZV8oMjAyMV9maWxtKQ&ntb=1",
                "https://en.wikipedia.org/wiki/Dune_(2021_film)",
            ),
        ];
        for (wrapped, real) in cases {
            assert_eq!(super::resolve_and_normalize(wrapped, &base).as_deref(), Some(real));
        }
        // An ordinary link is left alone.
        assert_eq!(
            super::resolve_and_normalize("https://www.spacex.com/launches/", &base).as_deref(),
            Some("https://www.spacex.com/launches/")
        );
    }

    #[test]
    fn automatic_page_fetch_rejects_private_and_credentialed_urls() {
        for raw in [
            "http://127.0.0.1/admin",
            "http://10.0.0.4/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/",
            "http://printer.local/",
            "https://user:secret@example.com/",
        ] {
            let url = reqwest::Url::parse(raw).expect("test URL");
            assert!(
                validate_public_http_url(&url).is_err(),
                "unsafe URL was accepted: {raw}"
            );
        }
    }

    #[test]
    fn public_ip_classifier_covers_reserved_ranges() {
        for raw in [
            "0.0.0.0",
            "10.1.2.3",
            "100.64.1.2",
            "172.16.0.1",
            "192.168.1.1",
            "198.18.0.1",
            "203.0.113.5",
            "224.0.0.1",
            "::1",
            "fc00::1",
            "fe80::1",
            "2001:db8::1",
        ] {
            assert!(
                !is_public_ip(raw.parse::<IpAddr>().expect("test IP")),
                "reserved IP was accepted: {raw}"
            );
        }
        assert!(is_public_ip("8.8.8.8".parse().unwrap()));
        assert!(is_public_ip("2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn yahoo_search_parser_extracts_and_unwraps_organic_results() {
        let html = r#"
            <div class="dd fst algo algo-sr">
              <div class="compTitle">
                <a data-matarget="algo"
                   href="https://r.search.yahoo.com/_ylt=abc/RV=2/RE=1/RO=10/RU=https%3A%2F%2Fexample.com%2Fguide%3Fpart%3D1/RK=2/RS=xyz">
                  <h3 class="title">Example guide</h3>
                </a>
              </div>
              <div class="compText"><p>A useful result from the public web.</p></div>
            </div>
        "#;
        let base = reqwest::Url::parse("https://search.yahoo.com/search?p=example").unwrap();
        let results = extract_search_results_yahoo(html, &base, 5);

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "Example guide");
        assert_eq!(results[0].url, "https://example.com/guide?part=1");
        assert_eq!(results[0].snippet, "A useful result from the public web.");
    }
}
