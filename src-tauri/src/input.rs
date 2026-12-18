//! Synthesized mouse and keyboard input via the `enigo` crate.
//!
//! Phase 2 of computer-use. These are dumb executors — they do exactly what
//! they're told. Safety (rate limits, kill switch, scope checks) lives at the
//! agent loop in Phase 3, not here.
//!
//! A fresh `Enigo` is created per call. Enigo's constructor is cheap on
//! Windows (it just records `Settings` and queries display metrics on demand),
//! so we don't bother caching one.

use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Result};
use enigo::{Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};

fn make_enigo() -> Result<Enigo> {
    Enigo::new(&Settings::default()).map_err(|e| anyhow!("Enigo init failed: {e:?}"))
}

/// Move the cursor to `(x, y)` (absolute, primary-monitor coords) and click.
/// `button` is one of `"left"`, `"right"`, `"double"` (case-insensitive).
pub fn click_at(x: i32, y: i32, button: &str) -> Result<()> {
    let mut enigo = make_enigo()?;
    enigo
        .move_mouse(x, y, Coordinate::Abs)
        .map_err(|e| anyhow!("Mouse move to ({x},{y}) failed: {e:?}"))?;

    match button.trim().to_lowercase().as_str() {
        "left" => enigo
            .button(Button::Left, Direction::Click)
            .map_err(|e| anyhow!("Left click failed: {e:?}"))?,
        "right" => enigo
            .button(Button::Right, Direction::Click)
            .map_err(|e| anyhow!("Right click failed: {e:?}"))?,
        "double" => {
            enigo
                .button(Button::Left, Direction::Click)
                .map_err(|e| anyhow!("Double-click first stroke failed: {e:?}"))?;
            // Windows' default double-click interval is configurable but
            // typically ~500ms max. 60ms is well inside that and feels like
            // a real double-click.
            thread::sleep(Duration::from_millis(60));
            enigo
                .button(Button::Left, Direction::Click)
                .map_err(|e| anyhow!("Double-click second stroke failed: {e:?}"))?;
        }
        other => {
            return Err(anyhow!(
                "Unknown button '{other}' — expected 'left', 'right', or 'double'"
            ))
        }
    }
    Ok(())
}

/// Type a literal string at the current cursor position. Does not handle
/// shortcuts (use `press_key` with a `"ctrl+a"`-style spec for that).
///
/// Enigo 0.6.1's `text()` batches every character into a single `SendInput`
/// call. Slower targets like Notepad drop or coalesce events from such a
/// burst — typing "hello greencube" came out as "hello eeeee" in testing.
/// We iterate char-by-char with a small sleep between events so Windows'
/// input queue has time to dispatch each one. Special characters mirror
/// enigo's own `text()` mapping so we don't regress newlines and tabs.
pub fn type_text(text: &str) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let mut enigo = make_enigo()?;
    let mut first = true;
    for c in text.chars() {
        if !first {
            // 15ms: fast enough to feel near-instant on short strings,
            // slow enough that Windows never drops a character. Empirical
            // sweet spot — tune if a Phase 3 target proves flakier.
            thread::sleep(Duration::from_millis(15));
        }
        first = false;

        let key = match c {
            '\n' => Key::Return,
            '\r' => continue, // matches enigo: ignore lone CR
            '\t' => Key::Tab,
            '\0' => return Err(anyhow!("Text contained a null byte")),
            other => Key::Unicode(other),
        };

        enigo
            .key(key, Direction::Click)
            .map_err(|e| anyhow!("Failed to type char {c:?}: {e:?}"))?;
    }
    Ok(())
}

/// Press a single key or a modifier+key combo like `"ctrl+a"` or
/// `"ctrl+shift+t"`. All but the last segment are treated as modifiers and
/// are held for the duration of the final key click, then released in
/// reverse order. Modifiers are released even if the final click errors,
/// so we don't leak stuck modifiers into the user's session.
pub fn press_key(combo: &str) -> Result<()> {
    let parts: Vec<&str> = combo
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return Err(anyhow!("Empty key spec: '{combo}'"));
    }

    let (last, modifiers) = parts.split_last().expect("non-empty checked above");
    let mod_keys: Vec<Key> = modifiers
        .iter()
        .map(|m| parse_key(m))
        .collect::<Result<_>>()?;
    let main_key = parse_key(last)?;

    let mut enigo = make_enigo()?;

    for m in &mod_keys {
        enigo
            .key(*m, Direction::Press)
            .map_err(|e| anyhow!("Modifier '{m:?}' press failed: {e:?}"))?;
    }

    let click_result = enigo
        .key(main_key, Direction::Click)
        .map_err(|e| anyhow!("Key '{main_key:?}' click failed: {e:?}"));

    // Release modifiers in reverse, even on click failure, to avoid stuck keys.
    for m in mod_keys.iter().rev() {
        if let Err(e) = enigo.key(*m, Direction::Release) {
            log::warn!("Failed to release modifier {m:?}: {e:?}");
        }
    }

    click_result
}

/// Primary monitor size in pixels. With a per-monitor DPI-aware process
/// (Tauri 2 is, by default) this returns physical pixels — which is the
/// coordinate space `click_at` operates in. With a DPI-unaware process it
/// would return scaled pixels, so verify before trusting on first run.
pub fn primary_display_size() -> Result<(i32, i32)> {
    let enigo = make_enigo()?;
    enigo
        .main_display()
        .map_err(|e| anyhow!("Display size query failed: {e:?}"))
}

fn parse_key(s: &str) -> Result<Key> {
    let normalized = s.trim().to_lowercase();
    Ok(match normalized.as_str() {
        "enter" | "return" => Key::Return,
        "escape" | "esc" => Key::Escape,
        "tab" => Key::Tab,
        "space" | "spacebar" => Key::Space,
        "backspace" | "bksp" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "insert" | "ins" => Key::Insert,
        "up" | "uparrow" | "arrowup" => Key::UpArrow,
        "down" | "downarrow" | "arrowdown" => Key::DownArrow,
        "left" | "leftarrow" | "arrowleft" => Key::LeftArrow,
        "right" | "rightarrow" | "arrowright" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "pgup" => Key::PageUp,
        "pagedown" | "pgdn" => Key::PageDown,
        "win" | "meta" | "super" | "cmd" | "command" => Key::Meta,
        "ctrl" | "control" => Key::Control,
        "alt" | "option" => Key::Alt,
        "shift" => Key::Shift,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        other if other.chars().count() == 1 => {
            // Single character — feed to Unicode. enigo on Windows
            // translates this to a virtual-key + shift state.
            Key::Unicode(other.chars().next().unwrap())
        }
        other => return Err(anyhow!("Unknown key: '{other}'")),
    })
}
