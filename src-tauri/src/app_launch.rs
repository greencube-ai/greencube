//! Launching apps for Background Mode — the agent's apps open off-screen
//! and unfocused so they run invisibly while the user keeps working.
//!
//! Why the before/after window diff: for plain Win32 apps the launched
//! process owns its window, so finding it by PID would be enough. But UWP
//! apps (Windows 11's Calculator, Settings, etc.) are launched through a
//! stub that exits immediately — the real window is owned by a different
//! process. Diffing the top-level window list before vs after the launch
//! finds the new window regardless of which process owns it.

use crate::no_window::NoConsoleWindow;
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use windows::Win32::Foundation::HWND;

use crate::uia;

/// Result of a successful background launch.
pub struct LaunchedApp {
    /// The new window's handle.
    pub hwnd: HWND,
    /// The process that owns that window.
    pub pid: u32,
}

/// Resolve a friendly app name to a launchable command. Known apps get a
/// direct mapping; anything else is passed through as-is (works if it's an
/// exe on PATH or a registered App Path).
fn resolve_command(name: &str) -> String {
    match name.trim().to_lowercase().as_str() {
        "calculator" | "calc" => "calc.exe".to_string(),
        "notepad" => "notepad.exe".to_string(),
        "wordpad" | "write" => "write.exe".to_string(),
        "paint" | "mspaint" => "mspaint.exe".to_string(),
        "explorer" | "file explorer" | "files" => "explorer.exe".to_string(),
        "settings" => "ms-settings:".to_string(),
        "cmd" | "command prompt" | "terminal" => "cmd.exe".to_string(),
        "snipping tool" | "snip" => "snippingtool.exe".to_string(),
        other => other.to_string(),
    }
}

/// Launch an app and move its window off-screen so it runs invisibly in
/// the background. Blocks until the window appears (or times out).
///
/// Approach: snapshot all top-level windows, launch, then poll for a
/// window that wasn't there before. The first new titled window is the
/// app. Move it off-screen and return its handle + owning PID.
///
/// Off-screen (not minimized) is deliberate: minimized modern apps stop
/// populating their UIA tree, which leaves the agent blind.
pub fn launch_offscreen(name: &str) -> Result<LaunchedApp> {
    let command = resolve_command(name);

    // Snapshot the window set BEFORE launching so we can diff.
    let before: std::collections::HashSet<isize> = uia::list_top_windows()
        .into_iter()
        .map(|h| h.0 as isize)
        .collect();

    // Launch. For protocol-style targets (ms-settings:) and shell items we
    // go through `cmd /C start`; for plain exes we spawn directly. Either
    // way we don't wait on the child — it runs detached. Dropping the
    // Child handle does NOT kill the process on Windows.
    let is_protocol = command.contains(':') && !command.contains('\\');
    let spawn_result = if is_protocol {
        Command::new("cmd").no_console_window()
            .args(["/C", "start", "", &command])
            .spawn()
    } else {
        Command::new(&command).spawn()
    };
    spawn_result
        .map_err(|e| anyhow!("Failed to launch '{name}' (resolved to '{command}'): {e}"))?;

    // Poll for a new window. UWP apps can take a couple seconds on a cold
    // start; 10 s is a generous ceiling.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        for hwnd in uia::list_top_windows() {
            if !before.contains(&(hwnd.0 as isize)) {
                // New window — this is (almost certainly) our app.
                uia::move_window_offscreen(hwnd);
                let pid = uia::pid_for_window(hwnd);
                return Ok(LaunchedApp { hwnd, pid });
            }
        }
        if Instant::now() > deadline {
            return Err(anyhow!(
                "Launched '{name}' but no new window appeared within 10 s. \
                 The app may have failed to start, or it reused an existing window."
            ));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}
