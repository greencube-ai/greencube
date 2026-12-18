//! Read a page through a real browser engine, for the pages a plain request
//! cannot get.
//!
//! Many news sites answer a plain HTTP request with a bot check — Reuters and
//! the New York Times a bare 401/403, AP News Cloudflare's "Just a moment…",
//! Bloomberg "Are you a robot?" (measured 2026-09-28) — and the web answer then
//! said "I could not verify" about things any browser could read. GreenCube is
//! a browser: WebView2 ships with Windows and the app itself runs on it. This
//! opens the page the way Edge would, waits for it to settle, and takes back
//! its title and text.
//!
//! Rules, because it loads other people's pages on the user's computer:
//!   * the window is never shown, and is closed whatever happens;
//!   * it is private (incognito): no cookies or site data are kept, so sites
//!     cannot follow the person from one question to the next;
//!   * sound and video are silenced before the page's own code runs;
//!   * the page gets no GreenCube API — it is an ordinary remote page;
//!   * it is a fallback only: after a plain fetch failed or met a bot check,
//!     for a few pages per answer, within a time limit;
//!   * nothing is forced: a paywall stays a paywall, and a page that still
//!     asks "are you human?" after loading is given up on, never "solved".

use std::sync::mpsc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// Set at startup. Without it (the bench tools, tests) this fallback is off.
static APP: OnceLock<AppHandle> = OnceLock::new();

pub fn set_app_handle(app: AppHandle) {
    let _ = APP.set(app);
}

pub fn available() -> bool {
    APP.get().is_some()
}

/// The page hands its text back by asking to go to this address, which never
/// loads: the navigation hook reads it and cancels. It is the one channel a
/// remote page has to us without being given any API.
const RETURN_HOST: &str = "gc-page-text.invalid";

/// Run before the page's own code. Silences media, waits for the page to be
/// loaded and quiet, skips bot-check interstitials (a solved check navigates
/// to the real page, where this runs again), then reports once.
const READER: &str = r#"
(function () {
  try {
    HTMLMediaElement.prototype.play = function () { return Promise.resolve(); };
    window.alert = window.confirm = window.prompt = function () {};
  } catch (e) {}
  // Not a sound: a video with "autoplay" starts without play(), and a page
  // can make its own with Web Audio; someone heard sound while GreenCube
  // answered (2026-10-13). Every audio and video is muted and stopped the
  // moment it appears, and Web Audio is not there to use.
  try {
    var hush = function (media) {
      try { media.autoplay = false; media.muted = true; media.volume = 0; media.pause(); } catch (e) {}
    };
    document.addEventListener("play", function (event) { hush(event.target); }, true);
    new MutationObserver(function () {
      var all = document.querySelectorAll("audio, video");
      for (var i = 0; i < all.length; i++) hush(all[i]);
    }).observe(document, { childList: true, subtree: true });
    var Silent = function () { throw new Error("no audio here"); };
    window.AudioContext = Silent;
    window.webkitAudioContext = Silent;
  } catch (e) {}
  var CHECKS = /just a moment|are you a robot|attention required|verify you are human|access denied|captcha/i;
  var sent = false;
  function send(payload) {
    sent = true;
    location.href = "https://gc-page-text.invalid/#" + encodeURIComponent(JSON.stringify(payload));
  }
  function report(last) {
    if (sent) return;
    var title = document.title || "";
    var text = (document.body && document.body.innerText) || "";
    if (CHECKS.test(title) || (text.length < 400 && CHECKS.test(text))) {
      // A check that passes moves on to the real page within seconds; one
      // still standing by now is a refusal, and waiting longer only costs.
      if (last) send({ b: 1 });
      return;
    }
    // Some pages build their text with script after "load": give a nearly
    // empty one until the last try.
    if (text.length < 400 && !last) return;
    send({ t: title.slice(0, 300), u: location.href, x: text.slice(0, 60000) });
  }
  window.addEventListener("load", function () { setTimeout(report, 1500); });
  setTimeout(report, 6000);
  setTimeout(function () { report(true); }, 9000);
})();
"#;

/// For testing on a real machine without anyone at the keyboard: when the app
/// starts with GREENCUBE_SELFTEST_BROWSER_FETCH="url;url;…", each address is
/// read through the hidden window a few seconds after launch and the result
/// is logged. Nothing happens without the variable.
pub fn run_self_test_if_asked() {
    let Ok(list) = std::env::var("GREENCUBE_SELFTEST_BROWSER_FETCH") else {
        return;
    };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        for (index, url) in list.split(';').map(str::trim).filter(|u| !u.is_empty()).enumerate() {
            let started = Instant::now();
            match fetch_with_browser(url, Duration::from_secs(20)) {
                Ok(page) => {
                    // The whole text, to see what an answer would be read from.
                    let _ = std::fs::write(
                        std::env::temp_dir().join(format!("gc-selftest-page-{index}.txt")),
                        &page.text,
                    );
                    log::info!(
                        "[selftest] OK {url} in {:.1} s: \"{}\", {} chars: {}",
                        started.elapsed().as_secs_f64(),
                        page.title,
                        page.text.len(),
                        page.text.chars().take(160).collect::<String>().replace('\n', " ")
                    )
                }
                Err(error) => log::info!(
                    "[selftest] FAILED {url} in {:.1} s: {error}",
                    started.elapsed().as_secs_f64()
                ),
            }
        }
        log::info!("[selftest] browser fetch done");
    });
}

#[derive(Debug)]
pub struct BrowserPage {
    pub final_url: String,
    pub title: String,
    pub text: String,
}

/// Open `url` in a hidden private window and return its text, or an error
/// after `limit`. Never panics, never leaves a window behind.
pub fn fetch_with_browser(url: &str, limit: Duration) -> Result<BrowserPage, String> {
    let app = APP.get().ok_or("no browser engine in this process")?;
    let parsed = reqwest::Url::parse(url).map_err(|error| error.to_string())?;
    crate::browser::validate_public_http_url(&parsed)?;
    let target = tauri::Url::parse(parsed.as_str()).map_err(|error| error.to_string())?;
    let label = format!(
        "gc-read-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or(0)
    );
    let (send, receive) = mpsc::channel::<String>();
    let created = on_main(app, {
        let label = label.clone();
        move |app| {
            WebviewWindowBuilder::new(app, &label, WebviewUrl::External(target))
                .visible(false)
                .focused(false)
                .skip_taskbar(true)
                .incognito(true)
                .initialization_script(READER)
                .on_navigation(move |to| {
                    if to.host_str() == Some(RETURN_HOST) {
                        if let Some(fragment) = to.fragment() {
                            let _ = send.send(fragment.to_string());
                        }
                        return false;
                    }
                    true
                })
                .build()
                .map(|_| ())
                .map_err(|error| error.to_string())
        }
    });
    if let Err(error) = created {
        // A late answer from the window thread may still open it: queue the
        // close behind it so nothing is left behind.
        close(app, &label);
        return Err(format!("could not open a browser window: {error}"));
    }
    let started = Instant::now();
    let result = receive
        .recv_timeout(limit)
        .map_err(|_| format!("the page did not settle within {} s", limit.as_secs()));
    close(app, &label);
    let payload = result?;
    let page = parse_payload(&payload)?;
    log::info!(
        "[read] browser engine read {} ({} chars, {:.1} s)",
        reqwest::Url::parse(&page.final_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default(),
        page.text.len(),
        started.elapsed().as_secs_f64()
    );
    Ok(page)
}

fn close(app: &AppHandle, label: &str) {
    let label = label.to_string();
    let _ = on_main(app, move |app| {
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.destroy();
        }
        Ok(())
    });
}

/// The page's report, decoded. Pure, so it can be tested without a browser.
fn parse_payload(fragment: &str) -> Result<BrowserPage, String> {
    let unreadable = || "the page's text could not be read back".to_string();
    let decoded = percent_decode(fragment).ok_or_else(unreadable)?;
    let value: serde_json::Value = serde_json::from_str(&decoded).map_err(|_| unreadable())?;
    if value["b"].as_i64() == Some(1) {
        return Err("the site still asks to prove a human is there".to_string());
    }
    let text = value["x"].as_str().ok_or_else(unreadable)?.trim().to_string();
    if text.len() < 200 {
        return Err(format!("the page has almost no text ({} characters)", text.len()));
    }
    Ok(BrowserPage {
        final_url: value["u"].as_str().unwrap_or_default().to_string(),
        title: value["t"].as_str().unwrap_or_default().to_string(),
        text,
    })
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn on_main<T, F>(app: &AppHandle, work: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
{
    let (send, receive) = mpsc::channel();
    let app_for_thread = app.clone();
    app.run_on_main_thread(move || {
        let _ = send.send(work(&app_for_thread));
    })
    .map_err(|error| error.to_string())?;
    receive
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| "the window thread did not answer".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_report_is_read_back() {
        let text = "word ".repeat(60);
        let payload = serde_json::json!({"t": "Tech | CNN", "u": "https://edition.cnn.com/tech", "x": text}).to_string();
        let encoded: String = payload
            .bytes()
            .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect();
        let page = parse_payload(&encoded).expect("read back");
        assert_eq!(page.title, "Tech | CNN");
        assert_eq!(page.final_url, "https://edition.cnn.com/tech");
        assert!(page.text.starts_with("word"));
    }

    #[test]
    fn a_page_with_almost_no_text_is_not_a_page() {
        let payload = serde_json::json!({"t": "x", "u": "https://a.example", "x": "short"}).to_string();
        let encoded: String = payload.bytes().map(|b| format!("%{b:02X}")).collect();
        assert!(parse_payload(&encoded).is_err());
    }

    #[test]
    fn a_bot_check_that_never_clears_is_a_refusal() {
        let encoded: String = r#"{"b":1}"#.bytes().map(|b| format!("%{b:02X}")).collect();
        assert!(parse_payload(&encoded).unwrap_err().contains("human"));
    }

    #[test]
    fn broken_percent_codes_are_refused_not_panicked_on() {
        assert!(percent_decode("%zz").is_none());
        assert!(percent_decode("abc%").is_some());
    }
}
