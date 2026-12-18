//! What Bing's results page sends GreenCube, asked exactly as the app asks
//! it: the titles read from it, and the page saved beside the tool to look at.
//! From the app Bing answered "When did the Berlin Wall fall?" with pages on
//! something else, while the same address asked by curl gave the right ones
//! (2026-10-14).
//!
//! cargo run --release --example probe_bing -- "when did the berlin wall fall"

fn main() {
    let query = std::env::args().nth(1).unwrap_or_else(|| "when did the berlin wall fall".to_string());
    let client = app_lib::browser::make_http_client(8).expect("client");
    let mut url = reqwest::Url::parse("https://www.bing.com/search").expect("address");
    url.query_pairs_mut().append_pair("q", &query).append_pair("setlang", "en-US").append_pair("cc", "us");
    match app_lib::browser::fetch_raw_page(&client, url.as_str(), app_lib::browser::USER_AGENT_BROWSER) {
        Ok((final_url, html)) => {
            println!("final address: {final_url}");
            println!("page: {} bytes", html.len());
            let base = reqwest::Url::parse(&final_url).expect("final address");
            for item in app_lib::browser::extract_search_results_bing(&html, &base, 10) {
                println!("- {} | {}", item.title, item.url);
            }
            std::fs::write("bing-page.html", &html).ok();
            println!("saved bing-page.html");
        }
        Err(error) => println!("failed: {error}"),
    }
}
