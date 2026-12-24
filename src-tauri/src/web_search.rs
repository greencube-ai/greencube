//! The web search providers. They differ in the address, what is sent and how the reply
//! is read; what a search reports back is the same for all of them.

use crate::browser::{SearchItem, USER_AGENT_BROWSER};
use crate::commands::*;
use reqwest::blocking::{Client, RequestBuilder};
use reqwest::{header, StatusCode, Url};
use serde_json::{json, Value};
use std::collections::HashSet;

pub(crate) struct ProviderSearchOutcome {
    pub(crate) provider_name: &'static str,
    pub(crate) search_url: String,
    pub(crate) final_url: String,
    pub(crate) results: Vec<OperatorBrowserWebSearchItem>,
}

pub(crate) struct ProviderSearchRun {
    pub(crate) outcome: Option<ProviderSearchOutcome>,
    pub(crate) trace_steps: Vec<OperatorBrowserWebSearchTraceStep>,
}

type Found = Result<Vec<OperatorBrowserWebSearchItem>, String>;

/// Where a search has got to: reported with its result or its failure.
struct At {
    provider: &'static str,
    asked: String,
    answered: String,
}

/// Runs one search and reports it. An `Err` is the reason it found nothing.
fn run(provider: &'static str, address: &str, query: &str, search: impl FnOnce(&mut At) -> Found) -> ProviderSearchRun {
    let mut at = At { provider, asked: address.to_string(), answered: String::new() };
    let found = search(&mut at).and_then(|results| {
        log::info!("[search] {} -> {} result(s)", at.provider, results.len());
        if results.is_empty() { Err("Provider returned no structured search results".to_string()) } else { Ok(results) }
    });
    let (results, note) = match found {
        Ok(results) => (results, "Provider returned structured search results".to_string()),
        Err(reason) => (Vec::new(), reason),
    };
    let At { provider, asked, answered } = at;
    let step = make_operator_web_search_trace_step(
        "search", provider, query, asked.clone(), answered.clone(), !results.is_empty(), results.len(), note,
    );
    ProviderSearchRun {
        outcome: (!results.is_empty()).then(|| ProviderSearchOutcome {
            provider_name: provider,
            search_url: asked,
            final_url: answered,
            results,
        }),
        trace_steps: vec![step],
    }
}

fn client(seconds: u64) -> Result<Client, String> {
    crate::browser::make_http_client(seconds).map_err(|error| format!("Failed to create HTTP client: {error}"))
}

pub(crate) fn address_with(base: &str, params: &[(&str, &str)]) -> Option<String> {
    let mut url = Url::parse(base).ok()?;
    url.query_pairs_mut().extend_pairs(params);
    Some(url.to_string())
}

// ── Result pages, no key ──────────────────────────────────────────────────────

type ReadPage = fn(&str, &Url, usize) -> Vec<SearchItem>;

fn read_page(at: &mut At, (final_url, html): (String, String), limit: usize, read: ReadPage) -> Found {
    let base = Url::parse(&final_url);
    at.answered = final_url;
    let base = base.map_err(|_| "Provider returned an invalid final URL")?;
    if let Some(reason) = search_challenge_reason(&html) {
        return Err(reason.to_string());
    }
    let items = read(&html, &base, limit.clamp(1, 10));
    Ok(items.into_iter().map(|SearchItem { title, url, snippet }| OperatorBrowserWebSearchItem { title, url, snippet }).collect())
}

fn search_challenge_reason(html: &str) -> Option<&'static str> {
    let lower = html.to_ascii_lowercase();
    if lower.contains("challenges.cloudflare.com/turnstile")
        || (lower.contains("captcha") && lower.contains("challenge/verify"))
        || lower.contains("id=\"challenge-form\"")
        || lower.contains("unfortunately, bots use duckduckgo too")
    {
        Some("Provider returned an anti-bot challenge instead of search results")
    } else {
        None
    }
}

fn search_page(
    provider: &'static str,
    address: &str,
    params: &[(&str, &str)],
    query: &str,
    limit: usize,
    seconds: u64,
    read: ReadPage,
) -> ProviderSearchRun {
    run(provider, address, query, |at| {
        let client = client(seconds)?;
        at.asked = address_with(address, params).ok_or("Failed to construct search URL")?;
        log::info!("[search] trying {provider}");
        let page = crate::browser::fetch_raw_page(&client, &at.asked, USER_AGENT_BROWSER)
            .map_err(|error| format!("Provider request failed: {error}"))?;
        read_page(at, page, limit, read)
    })
}

pub(crate) fn run_bing_html_search(query: &str, limit: usize) -> ProviderSearchRun {
    let params = [("q", query), ("setlang", "en-US"), ("cc", "us")];
    search_page("Bing", "https://www.bing.com/search", &params, query, limit, 5, crate::browser::extract_search_results_bing)
}

pub(crate) fn run_yahoo_html_search(query: &str, limit: usize) -> ProviderSearchRun {
    let params = [("p", query), ("n", "10"), ("vl", "lang_en")];
    search_page("Yahoo", "https://search.yahoo.com/search", &params, query, limit, 7, crate::browser::extract_search_results_yahoo)
}

/// Brave's public results page; the paid API with the person's own key is `run_brave_api_search`.
pub(crate) fn run_brave_html_search(query: &str, limit: usize) -> ProviderSearchRun {
    let params = [("source", "web"), ("q", query)];
    search_page("Brave", "https://search.brave.com/search", &params, query, limit, 5, crate::browser::extract_search_results_brave)
}

/// Asked with a form, as its own page does. DuckDuckGo Lite gave no results in 47 of 47
/// tries in the logs (10-12 Nov): only the HTML page is asked.
pub(crate) fn run_duckduckgo_html_search(query: &str, limit: usize) -> ProviderSearchRun {
    const FORM_ADDRESS: &str = "https://html.duckduckgo.com/html/";
    run("DuckDuckGo", "https://duckduckgo.com/", query, |at| {
        let client = client(5)?;
        at.provider = "DuckDuckGo HTML";
        let page_address = std::mem::replace(&mut at.asked, FORM_ADDRESS.to_string());
        log::info!("[search] trying {}", at.provider);
        // Searches are the slowest thing GreenCube does (30-70s on a laptop) and the most
        // common "why is it taking so long". The query is never recorded: it is the
        // person's question in their own words.
        log_activity("search", format!("asking {}", at.provider));
        let form = [("q", query), ("kl", "us-en")];
        let search_url = address_with(&page_address, &form).ok_or("Failed to construct search URL")?;
        let page = crate::browser::post_form_page(&client, FORM_ADDRESS, USER_AGENT_BROWSER, &form).map_err(|error| {
            log::info!("[search] {} failed: {error}", at.provider);
            format!("Provider request failed: {error}")
        })?;
        at.asked = search_url;
        read_page(at, page, limit, crate::browser::extract_search_results_ddg)
    })
}

// ── JSON providers ────────────────────────────────────────────────────────────

pub(crate) fn wants_json(request: RequestBuilder) -> RequestBuilder {
    request.header(header::USER_AGENT, USER_AGENT_BROWSER).header(header::ACCEPT, "application/json")
}

fn with_json(request: RequestBuilder, body: Value) -> RequestBuilder {
    request.header(header::CONTENT_TYPE, "application/json").body(body.to_string())
}

/// `refused` says why a reply with an error status is no answer; without it the reply is
/// read whatever its status.
fn json_reply(at: &mut At, request: RequestBuilder, refused: Option<fn(StatusCode, &str) -> String>) -> Result<Value, String> {
    log::info!("[search] trying {}", at.provider);
    let response = request.send().map_err(|error| format!("Provider request failed: {error}"))?;
    at.answered = response.url().to_string();
    let status = response.status();
    let body = response.text().map_err(|error| format!("Failed to read provider response: {error}"))?;
    match refused {
        Some(reason) if !status.is_success() => Err(reason(status, &body)),
        _ => serde_json::from_str(&body).map_err(|error| format!("Provider returned invalid JSON: {error}")),
    }
}

/// The results in `list` that have a title and an address. `read` gives title, address, text.
fn items_in(list: &Value, limit: usize, read: impl Fn(&Value) -> [Option<&str>; 3]) -> Vec<OperatorBrowserWebSearchItem> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let [title, url, snippet] = read(item).map(|text| text.unwrap_or("").trim());
            (!title.is_empty() && !url.is_empty()).then(|| OperatorBrowserWebSearchItem {
                title: crate::browser::truncate_chars(title, 180),
                url: url.to_string(),
                snippet: crate::browser::truncate_chars(snippet, 280),
            })
        })
        .take(limit.clamp(1, 10))
        .collect()
}

#[allow(dead_code)]
pub(crate) fn run_firecrawl_search(query: &str, limit: usize) -> ProviderSearchRun {
    let address = format!("{}/search", configured_firecrawl_base_url().trim_end_matches('/'));
    run("Firecrawl", &address, query, |at| {
        let key = crate::connections::from_env("FIRECRAWL_API_KEY").ok_or("Firecrawl API key not configured")?;
        let request = wants_json(client(8)?.post(&address)).bearer_auth(key);
        let body = json!({
            "query": query, "limit": limit.clamp(1, 10), "sources": ["web"], "ignoreInvalidURLs": true, "timeout": 30_000,
        });
        Ok(parse_firecrawl_results(&json_reply(at, with_json(request, body), Some(firecrawl_failure_reason))?, limit))
    })
}

pub(crate) fn parse_firecrawl_results(value: &Value, limit: usize) -> Vec<OperatorBrowserWebSearchItem> {
    items_in(&value["data"]["web"], limit, |item| {
        let about = &item["metadata"];
        [
            item["title"].as_str().or(about["title"].as_str()),
            item["url"].as_str().or(about["sourceURL"].as_str()).or(about["url"].as_str()),
            item["description"].as_str().or(item["markdown"].as_str()),
        ]
    })
}

#[allow(dead_code)]
pub(crate) fn run_tavily_search(query: &str, limit: usize) -> ProviderSearchRun {
    const ADDRESS: &str = "https://api.tavily.com/search";
    run("Tavily", ADDRESS, query, |at| {
        let key = crate::connections::from_env("TAVILY_API_KEY").ok_or("Tavily API key not configured")?;
        let body = json!({
            "api_key": key, "query": query, "max_results": limit.clamp(1, 10), "search_depth": "advanced",
            "include_answer": false, "include_raw_content": false, "topic": "general",
        });
        let reply = json_reply(at, with_json(wants_json(client(5)?.post(ADDRESS)), body), None)?;
        Ok(items_in(&reply["results"], limit, |item| {
            [item["title"].as_str(), item["url"].as_str(), item["content"].as_str().or(item["raw_content"].as_str())]
        }))
    })
}

#[allow(dead_code)]
pub(crate) fn run_exa_search(query: &str, limit: usize) -> ProviderSearchRun {
    const ADDRESS: &str = "https://api.exa.ai/search";
    run("Exa", ADDRESS, query, |at| {
        let key = crate::connections::from_env("EXA_API_KEY").ok_or("Exa API key not configured")?;
        let body = json!({
            "query": query, "numResults": limit.clamp(1, 10), "type": "auto", "contents": {"text": {"maxCharacters": 400}},
        });
        let request = wants_json(client(5)?.post(ADDRESS)).header("x-api-key", key);
        let reply = json_reply(at, with_json(request, body), None)?;
        Ok(items_in(&reply["results"], limit, |item| {
            [item["title"].as_str(), item["url"].as_str(), item["text"].as_str().or(item["highlight"].as_str())]
        }))
    })
}

pub(crate) fn run_brave_api_search(query: &str, limit: usize) -> ProviderSearchRun {
    const ADDRESS: &str = "https://api.search.brave.com/res/v1/web/search";
    run("Brave API", ADDRESS, query, |at| {
        let key = crate::connections::from_env("BRAVE_SEARCH_API_KEY").ok_or("Brave Search API key not configured")?;
        let client = client(5)?;
        let count = limit.clamp(1, 10).to_string();
        let params = [("q", query), ("count", &count), ("search_lang", "en"), ("country", "US"), ("safesearch", "off")];
        at.asked = address_with(ADDRESS, &params).ok_or("Failed to construct Brave API URL")?;
        let request = wants_json(client.get(&at.asked)).header("X-Subscription-Token", key);
        Ok(parse_brave_api_results(&json_reply(at, request, Some(brave_api_failure_reason))?, limit))
    })
}

pub(crate) fn parse_brave_api_results(value: &Value, limit: usize) -> Vec<OperatorBrowserWebSearchItem> {
    items_in(&value["web"]["results"], limit, |item| {
        [item["title"].as_str(), item["url"].as_str(), item["description"].as_str()]
    })
}

/// You.com's keyless search: "No API key, no account, no credit card. 100 Web
/// Search API queries/day" for each connection (you.com/pricing, 2026-10-12),
/// the default of AnythingLLM. It answered from a cloud server every scraped
/// search page refused, in about a second, with dated results. When the day's
/// queries are used up it fails like any page and the others answer.
pub(crate) fn run_youcom_keyless_search(query: &str, limit: usize) -> ProviderSearchRun {
    const ADDRESS: &str = "https://api.you.com/v1/agents/search";
    let max = limit.clamp(1, 10);
    run("You.com", ADDRESS, query, |at| {
        at.asked = address_with(ADDRESS, &[("query", query), ("count", &max.to_string())]).expect("a fixed address");
        // About a second as a rule; one answer took 6 s (2026-10-12).
        let client = client(8)?;
        log::info!("[search] trying You.com");
        let response = wants_json(client.get(&at.asked)).send().map_err(|error| format!("Provider request failed: {error}"))?;
        at.answered = response.url().to_string();
        let status = response.status();
        if !status.is_success() {
            return Err(format!("Provider returned HTTP {}", status.as_u16()));
        }
        let reply = response.text().ok().and_then(|body| serde_json::from_str(&body).ok());
        Ok(parse_youcom_results(&reply.ok_or("Provider returned no readable JSON")?, max))
    })
}

/// You.com's results as search items: web results, then news. Pure, for
/// tests.
pub(crate) fn parse_youcom_results(value: &Value, max: usize) -> Vec<OperatorBrowserWebSearchItem> {
    let section = |name: &str| value["results"][name].as_array().cloned().unwrap_or_default();
    let mut seen = HashSet::new();
    section("web")
        .into_iter()
        .chain(section("news"))
        .filter_map(|item| {
            let url = item["url"].as_str()?.trim().to_string();
            let title = item["title"].as_str()?.trim().to_string();
            if url.is_empty() || title.is_empty() || !seen.insert(url.clone()) {
                return None;
            }
            let mut said: Vec<String> = item["snippets"]
                .as_array()
                .map(|snippets| snippets.iter().filter_map(|s| s.as_str()).map(|s| s.trim().to_string()).collect())
                .unwrap_or_default();
            if let Some(description) = item["description"].as_str().map(str::trim).filter(|d| !d.is_empty()) {
                if !said.iter().any(|s| s.contains(description)) {
                    said.insert(0, description.to_string());
                }
            }
            // Not "page_age": it is when You.com last saw the page, not when the
            // text was written. A Reuters topic page's old summary ("the
            // frontrunner for the Republican nomination in the 2024 election")
            // came dated today, and the answer said "Reuters on October 12,
            // 2026, stated…" (2026-10-12).
            let snippet = truncate_chars(&said.join(" "), 400);
            Some(OperatorBrowserWebSearchItem { title, url, snippet })
        })
        .take(max)
        .collect()
}

fn failure_reason(provider: &str, endpoint: &str, status: StatusCode, body: &str) -> String {
    let body_hint = truncate_chars(&normalize_auto_web_lookup_text(body), 180);
    let reason = match status {
        StatusCode::TOO_MANY_REQUESTS => "monthly or rate-limit quota reached".to_string(),
        StatusCode::PAYMENT_REQUIRED => "billing or monthly spend cap reached".to_string(),
        StatusCode::FORBIDDEN => format!("subscription is not allowed to use this {endpoint}"),
        StatusCode::UNAUTHORIZED => "API key was rejected".to_string(),
        _ => "provider returned an unsuccessful response".to_string(),
    };
    let hint = if body_hint.is_empty() { String::new() } else { format!("; {body_hint}") };
    format!("{provider} unavailable: {reason} (HTTP {status}{hint})")
}

pub(crate) fn firecrawl_failure_reason(status: StatusCode, body: &str) -> String {
    failure_reason("Firecrawl", "endpoint", status, body)
}

pub(crate) fn brave_api_failure_reason(status: StatusCode, body: &str) -> String {
    failure_reason("Brave API", "Brave endpoint", status, body)
}
