//! Open the page the AI just built, in a window nobody sees, and watch it fail.
//!
//! The project check reads the files and catches what can be seen without
//! running them — a name nothing defines, a module loaded as a plain script.
//! It cannot catch the rest: a button wired to a function that throws, an
//! element looked up before it exists, a typo in a property. Those only appear
//! when the page runs, and the person meets them as "I clicked start and
//! nothing happened" (2026-09-20, a real user's first game).
//!
//! Everyone else's answer to this is a container with a browser in it. Almost
//! nobody has Docker, so that check never runs on a real customer's PC. We do
//! not need one: GreenCube IS a browser. Opening the finished page in a hidden
//! window for three seconds and collecting whatever it throws costs nothing,
//! needs nothing installed, and catches exactly the failures that make a
//! generated app look broken.
//!
//! Rules this follows, because it runs code a model wrote on someone's machine:
//!   * the window is never shown and never outlives the check;
//!   * it gets no GreenCube APIs — it is an ordinary page in an ordinary
//!     webview, the same as the artifact viewer already does;
//!   * it is given three seconds, then closed whatever happened;
//!   * ANY failure of the check itself is silent. A build must never fail
//!     because the checker could not run.

use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// How long the page gets to load and throw. Long enough for a script to run
/// and a first frame to draw; short enough that nobody notices it happened.
/// Four, since the check also presses the page's buttons once it has loaded.
const WATCH_FOR: Duration = Duration::from_secs(5);

/// The page reports back by writing into its own title, which is the one
/// channel a plain file:// page shares with us without being handed any API.
const TITLE_MARKER: &str = "GCERR:";

/// Collected into the title as they happen. Deliberately tiny: this script is
/// injected before the page's own code, so it must not depend on anything.
const WATCHER: &str = r#"
(function () {
  var seen = [];
  var pressing = "";
  function note(text) {
    if (!text) return;
    text = String(text).slice(0, 300);
    if (pressing) text += " (after pressing \"" + pressing + "\")";
    if (seen.indexOf(text) !== -1) return;
    seen.push(text);
    try { document.title = "GCERR:" + JSON.stringify(seen.slice(0, 8)); } catch (e) {}
  }
  window.addEventListener("error", function (event) {
    if (event && event.message) {
      note(event.message + (event.filename ? " (" + event.filename.split("/").pop() + (event.lineno ? ":" + event.lineno : "") + ")" : ""));
    } else if (event && event.target && event.target.src) {
      note("could not load " + String(event.target.src).split("/").pop());
    }
  }, true);
  window.addEventListener("unhandledrejection", function (event) {
    note("unhandled promise rejection: " + (event && event.reason ? event.reason : "unknown"));
  });
  var realError = console.error;
  console.error = function () {
    note(Array.prototype.join.call(arguments, " "));
    try { realError.apply(console, arguments); } catch (e) {}
  };
  // Loading is not using. A calendar loaded clean and then threw on every
  // button ("getAllTasks is not a function"): all four dead, and this check
  // saw nothing (robot, 2026-10-24). So each button is pressed once. Nothing
  // it does can reach the person: storage is a throwaway copy (every Code tab
  // page shares one origin), dialogs answer by themselves, forms never send,
  // and a button that deletes or resets is left alone.
  function scratchStorage() {
    var data = {};
    return {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
      setItem: function (key, value) { data[key] = String(value); },
      removeItem: function (key) { delete data[key]; },
      clear: function () { data = {}; },
      key: function (i) { return Object.keys(data)[i] || null; },
      get length() { return Object.keys(data).length; }
    };
  }
  try { Object.defineProperty(window, "localStorage", { value: scratchStorage(), configurable: true }); } catch (e) {}
  try { Object.defineProperty(window, "sessionStorage", { value: scratchStorage(), configurable: true }); } catch (e) {}
  var dialogs = 0;
  window.alert = function () { dialogs++; };
  window.confirm = function () { dialogs++; return true; };
  window.prompt = function () { dialogs++; return "Test"; };
  window.open = function () { dialogs++; return null; };
  document.addEventListener("submit", function (event) { event.preventDefault(); }, true);
  // Boxes filled first, as a person would: an "Add Task" that returns early
  // on an empty box never reaches the line that throws ("addTask is not a
  // function", E2B calendar, 2026-10-26).
  function fillEmptyBoxes() {
    var boxes = document.querySelectorAll("input, textarea");
    var today = new Date().toISOString().slice(0, 10);
    var by = { date: today, time: "12:00", number: "1", email: "test@example.com", "datetime-local": today + "T12:00" };
    Array.prototype.forEach.call(boxes, function (box) {
      var type = String(box.type || "text").toLowerCase();
      if (/^(button|submit|reset|checkbox|radio|file|hidden|range|color)$/.test(type) || box.value) return;
      try {
        box.value = by[type] || "Test";
        box.dispatchEvent(new Event("input", { bubbles: true }));
        box.dispatchEvent(new Event("change", { bubbles: true }));
      } catch (e) {}
    });
  }
  // What a person could see change: nothing on screen after a press means the
  // button is dead, thrown error or not. A handler never written, or one bound
  // to the wrong box, throws nothing (20 of 59 dead buttons, robot, 2026-10-31).
  function pageNow() {
    var values = "";
    Array.prototype.forEach.call(document.querySelectorAll("input, textarea, select"), function (box) { values += "|" + box.value + box.checked; });
    var drawn = "";
    Array.prototype.slice.call(document.querySelectorAll("canvas"), 0, 3).forEach(function (canvas) { try { var image = canvas.toDataURL(); drawn += image.length + image.slice(-40); } catch (e) { drawn += Math.random(); } });
    return shownNow() + values;
  }
  // The page without what is typed in its boxes: an "Add" that only empties its
  // box changed nothing a person sees. E2B's calendar saved each task to a list
  // the calendar never drew from, so "Add Task" cleared the box and nothing
  // appeared; it passed this check and the repair was never asked (robot,
  // 2026-11-05).
  function shownNow() {
    var drawn = "";
    Array.prototype.slice.call(document.querySelectorAll("canvas"), 0, 3).forEach(function (canvas) { try { var image = canvas.toDataURL(); drawn += image.length + image.slice(-40); } catch (e) { drawn += Math.random(); } });
    return document.body.innerHTML + drawn + window.scrollY + location.href + dialogs;
  }
  var ADDS = /^\s*(\+\s*)?(add|a\u00f1adir|anadir|agregar|create|crear|new|nuevo|nueva)\b/i;
  function labelOf(button) {
    return String(button.innerText || button.value || button.getAttribute("aria-label") || "").trim().slice(0, 40);
  }
  function press(button, then) {
    var before = pageNow(), shownBefore = shownNow();
    pressing = labelOf(button) || "a button";
    try { button.click(); } catch (e) { note(e && e.message ? e.message : String(e)); }
    pressing = "";
    setTimeout(function () { then(pageNow() !== before, shownNow() !== shownBefore); }, 130);
  }
  var FOUND = "button, input[type=button], input[type=submit], [role=button]";
  var UNDOES = /delete|remove|clear|reset|erase|borra|elimina|quita|limpia|reinicia/i;
  function canPress(button) { return !button.disabled && button.offsetParent !== null; }
  function pressEveryButton() {
    fillEmptyBoxes();
    var buttons = Array.prototype.slice.call(document.querySelectorAll(FOUND), 0, 8).filter(canPress);
    var again = [];
    buttons.forEach(function (button, i) {
      setTimeout(function () {
        var label = labelOf(button);
        if (UNDOES.test(label)) { again.push(label); return; }
        press(button, function (changed, shown) { if (!changed || (ADDS.test(label) && !shown)) again.push(label); });
      }, 170 * i);
    });
    // Twice before calling one dead: "Add" may need a day picked first, and
    // what undoes needs something there to undo, so those wait for this pass.
    setTimeout(function () { pressAgain(again); }, 170 * buttons.length + 120);
  }
  function pressAgain(labels) {
    if (!labels.length) return;
    fillEmptyBoxes();
    // A person picks a day first: a cell reading 15, whatever the page calls it. "Add
    // Task" adds to the day picked, and was reported dead (E4B, robot, 2026-10-31).
    var day = document.querySelector("[data-date], [data-day], .calendar-day, .day-cell, .day:not(.empty)")
      || Array.prototype.filter.call(document.querySelectorAll("body *"), function (el) { return !el.closest("button") && el.children.length <= 2 && /^\s*15\s*$/.test(el.innerText || ""); })[0];
    if (day) { try { day.click(); } catch (e) {} }
    labels.slice(0, 8).forEach(function (label, i) {
      setTimeout(function () {
        fillEmptyBoxes();
        var now = Array.prototype.slice.call(document.querySelectorAll(FOUND)).filter(function (button) { return canPress(button) && labelOf(button) === label; })[0];
        if (!now) return;
        var named = now.id ? " (#" + now.id + ")" : now.className ? " (." + String(now.className).split(/\s+/)[0] + ")" : "";
        press(now, function (changed, shown) {
          if (!changed) note("The \"" + (label || "unnamed") + "\" button" + named + " does nothing: the page does not change when it is pressed");
          else if (ADDS.test(label) && !shown) note("The \"" + label + "\" button" + named + " shows nothing new: it empties its box, but what it adds never appears on the page");
        });
      }, 170 * i + 60);
    });
  }
  window.addEventListener("load", function () { setTimeout(pressEveryButton, 800); });
  // The same id on several elements: the code that builds them ran more than
  // once and only the first is wired. E4B's habit tracker drew itself four
  // times, four "Add Habit" buttons, none answering, and nothing threw
  // (robot, 2026-10-26).
  window.addEventListener("load", function () {
    setTimeout(function () {
      var counts = {};
      Array.prototype.forEach.call(document.querySelectorAll("[id]"), function (el) { if (el.id) counts[el.id] = (counts[el.id] || 0) + 1; });
      Object.keys(counts).forEach(function (id) {
        if (counts[id] > 1) note(counts[id] + " elements share the id \"" + id + "\": the code that builds them runs more than once, and only the first one is wired up");
      });
    }, 2600);
  });
  // A page that sets its own title would hide what was found.
  setInterval(function () {
    if (seen.length && String(document.title).indexOf("GCERR:") !== 0) {
      try { document.title = "GCERR:" + JSON.stringify(seen.slice(0, 8)); } catch (e) {}
    }
  }, 150);
})();
"#;

/// Open `index_html` invisibly and return whatever it complained about.
///
/// An empty list means either "nothing went wrong" or "the check could not
/// run", and the caller treats those the same: a build is never held up by
/// this.
pub fn errors_when_opened(app: &AppHandle, folder: &Path, index_html: &Path) -> Vec<String> {
    // Served the way Open serves it, so the check sees what the person will:
    // from a file, a page's module scripts never load at all (2026-10-23).
    let served = crate::page_server::url_for(folder, index_html).ok().and_then(|url| tauri::Url::parse(&url).ok());
    let Some(url) = served.or_else(|| tauri::Url::from_file_path(index_html).ok()) else {
        return Vec::new();
    };
    // A window label is per-app unique; the clock keeps repeat builds apart.
    let label = format!(
        "gc-smoke-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_millis())
            .unwrap_or(0)
    );

    // What the page wrote into its title, heard as it changes. The window's
    // own title never follows the page's, so read alone it was always empty:
    // not one error reported in any log since 2026-10-21, while the robot
    // found pages throwing on every button (2026-10-24).
    let heard: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let created = on_main(app, {
        let label = label.clone();
        let heard = heard.clone();
        move |app| {
            WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
                .visible(false)
                .focused(false)
                .skip_taskbar(true)
                .initialization_script(WATCHER)
                .on_document_title_changed(move |_, title| {
                    if let (Some(found), Ok(mut slot)) = (parse_reported_errors(&title), heard.lock()) {
                        *slot = found;
                    }
                })
                .build()
                .map(|_| ())
                .map_err(|error| error.to_string())
        }
    });
    if let Err(error) = created {
        log::info!("Could not open the built page to check it: {error}");
        return Vec::new();
    }

    let started = Instant::now();
    let mut reported = Vec::new();
    while started.elapsed() < WATCH_FOR {
        std::thread::sleep(Duration::from_millis(400));
        if let Ok(slot) = heard.lock() {
            if !slot.is_empty() {
                reported = slot.clone();
            }
        }
        let title = on_main(app, {
            let label = label.clone();
            move |app| {
                app.get_webview_window(&label)
                    .ok_or_else(|| "window closed".to_string())
                    .and_then(|window| window.title().map_err(|error| error.to_string()))
            }
        });
        match title {
            Ok(title) => {
                if let Some(found) = parse_reported_errors(&title) {
                    reported = found;
                }
            }
            // The window is gone; nothing more to read.
            Err(_) => break,
        }
    }

    let _ = on_main(app, {
        let label = label.clone();
        move |app| {
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.close();
            }
            Ok(())
        }
    });

    if !reported.is_empty() {
        log::info!(
            "The built page reported {} problem(s) when opened: {}",
            reported.len(),
            reported.join(" | ")
        );
    }
    reported
}

/// Run something on the thread that owns the windows and wait for its answer.
/// Builds happen on a worker thread, and windows may only be touched from the
/// main one.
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

/// Pull the list back out of the page's title.
pub fn parse_reported_errors(title: &str) -> Option<Vec<String>> {
    let payload = title.trim().strip_prefix(TITLE_MARKER)?;
    let parsed: Vec<String> = serde_json::from_str(payload).ok()?;
    let cleaned: Vec<String> = parsed
        .into_iter()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_come_back_out_of_the_title() {
        let title = r#"GCERR:["canvas is not defined (game.js)","PADDLE_SPEED is not defined"]"#;
        let errors = parse_reported_errors(title).expect("two errors");
        assert_eq!(errors.len(), 2);
        assert!(errors[0].contains("canvas is not defined"));
    }

    #[test]
    fn an_ordinary_title_is_not_an_error_report() {
        assert!(parse_reported_errors("Pong").is_none());
        assert!(parse_reported_errors("").is_none());
        assert!(parse_reported_errors("GCERR:not json").is_none());
        assert!(parse_reported_errors("GCERR:[]").is_none());
    }

    /// The watcher is injected before the page's own code and must not depend
    /// on anything the page provides.
    #[test]
    fn the_watcher_script_stands_alone() {
        assert!(WATCHER.contains("addEventListener(\"error\""));
        assert!(WATCHER.contains("unhandledrejection"));
        assert!(WATCHER.contains("console.error"));
        assert!(!WATCHER.contains("__TAURI"), "it gets no GreenCube APIs");
        assert!(WATCHER.contains(TITLE_MARKER));
        assert!(WATCHER.contains("does nothing"));
        assert!(WATCHER.contains("shows nothing new:"));
    }
}
