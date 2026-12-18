//! A real interactive terminal for the Developer Code screen.
//!
//! A pseudo-terminal runs the person's normal shell inside their project
//! folder, exactly as if they had opened PowerShell or Terminal there
//! themselves. Nothing here is driven by the AI: only keystrokes typed into
//! the terminal panel reach it. The AI's own project tasks still go through
//! `code_runtime`, with its allowlist and approvals.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const OUTPUT_EVENT: &str = "terminal-output";
pub const EXIT_EVENT: &str = "terminal-exit";

/// Output is sent in chunks this big at most, so a command that prints a lot
/// cannot flood the webview with one enormous event.
const READ_CHUNK_BYTES: usize = 8 * 1024;
/// A handful of terminals is plenty; this stops a runaway UI from spawning
/// shells without end.
const MAX_SESSIONS: usize = 8;

struct Session {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
}

fn sessions() -> &'static Mutex<HashMap<String, Session>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Session>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Clone, Serialize)]
struct TerminalOutput {
    id: String,
    data: String,
}

#[derive(Clone, Serialize)]
struct TerminalExit {
    id: String,
}

/// The shell someone would get if they opened a terminal themselves.
/// Only plain names (letters, digits, `_`) are set, so nothing odd reaches the shell.
fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn default_shell() -> CommandBuilder {
    #[cfg(windows)]
    {
        let mut command = CommandBuilder::new("powershell.exe");
        command.arg("-NoLogo");
        // Tools installed with npm start through small local scripts, which a
        // fresh Windows refuses to run. This shell alone allows local scripts,
        // as a developer's own terminal does; downloaded ones still need a signature.
        command.args(["-ExecutionPolicy", "RemoteSigned"]);
        command
    }
    #[cfg(not(windows))]
    {
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| {
                if cfg!(target_os = "macos") {
                    "/bin/zsh".to_string()
                } else {
                    "/bin/bash".to_string()
                }
            });
        let mut command = CommandBuilder::new(shell);
        command.arg("-l");
        command
    }
}

/// Splits bytes into the longest valid UTF-8 prefix and the unfinished tail,
/// so a character cut in half by a read is completed by the next read instead
/// of turning into replacement marks.
fn take_utf8(buffer: &mut Vec<u8>) -> String {
    match std::str::from_utf8(buffer) {
        Ok(text) => {
            let text = text.to_string();
            buffer.clear();
            text
        }
        Err(error) => {
            let valid = error.valid_up_to();
            // An invalid byte (not just an unfinished one) is replaced rather
            // than held forever.
            if error.error_len().is_some() {
                let text = String::from_utf8_lossy(buffer).into_owned();
                buffer.clear();
                return text;
            }
            let text = String::from_utf8_lossy(&buffer[..valid]).into_owned();
            buffer.drain(..valid);
            text
        }
    }
}

fn clamp_size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 500),
        cols: cols.clamp(10, 1000),
        pixel_width: 0,
        pixel_height: 0,
    }
}

#[tauri::command]
pub fn terminal_start(
    folder: String,
    cols: u16,
    rows: u16,
    env: Option<HashMap<String, String>>,
    run: Option<Vec<String>>,
    app: AppHandle,
) -> Result<String, String> {
    let cwd = PathBuf::from(folder.trim())
        .canonicalize()
        .map_err(|_| "That project folder is no longer available.".to_string())?;
    if !cwd.is_dir() {
        return Err("That project folder is no longer available.".to_string());
    }
    {
        let open = sessions().lock().map_err(|_| "Terminal state is unavailable.".to_string())?;
        if open.len() >= MAX_SESSIONS {
            return Err("Too many terminals are open. Close one first.".to_string());
        }
    }

    let pair = native_pty_system()
        .openpty(clamp_size(cols, rows))
        .map_err(|error| format!("Could not open a terminal: {error}"))?;
    let mut command = default_shell();
    command.cwd(&cwd);
    command.env("TERM", "xterm-256color");
    for (name, value) in env.unwrap_or_default() {
        if is_env_name(&name) {
            command.env(name, value);
        }
    }
    let child = pair
        .slave
        .spawn_command(command)
        .map_err(|error| format!("Could not start the shell: {error}"))?;
    // The slave end belongs to the shell now; keeping it open here would stop
    // the reader from seeing the shell exit.
    drop(pair.slave);

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|error| format!("Could not read the terminal: {error}"))?;
    let mut writer = pair
        .master
        .take_writer()
        .map_err(|error| format!("Could not write to the terminal: {error}"))?;
    // Lines to run first, typed in as the person would: the shell reads them
    // when it is ready, and the person sees each one and its output.
    for line in run.unwrap_or_default() {
        let line = line.replace(['\r', '\n'], " ");
        if !line.trim().is_empty() {
            let _ = writer.write_all(format!("{line}\r").as_bytes());
        }
    }
    let _ = writer.flush();

    let id = uuid::Uuid::new_v4().to_string();
    sessions()
        .lock()
        .map_err(|_| "Terminal state is unavailable.".to_string())?
        .insert(
            id.clone(),
            Session {
                master: pair.master,
                writer,
                child,
            },
        );

    let thread_id = id.clone();
    std::thread::spawn(move || {
        let mut chunk = [0u8; READ_CHUNK_BYTES];
        let mut pending = Vec::new();
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    pending.extend_from_slice(&chunk[..read]);
                    let data = take_utf8(&mut pending);
                    if !data.is_empty() {
                        let _ = app.emit(
                            OUTPUT_EVENT,
                            TerminalOutput {
                                id: thread_id.clone(),
                                data,
                            },
                        );
                    }
                }
            }
        }
        if let Ok(mut open) = sessions().lock() {
            if let Some(mut session) = open.remove(&thread_id) {
                let _ = session.child.kill();
            }
        }
        let _ = app.emit(EXIT_EVENT, TerminalExit { id: thread_id });
    });

    Ok(id)
}

#[tauri::command]
pub fn terminal_write(id: String, data: String) -> Result<(), String> {
    let mut open = sessions().lock().map_err(|_| "Terminal state is unavailable.".to_string())?;
    let session = open
        .get_mut(&id)
        .ok_or_else(|| "This terminal has closed.".to_string())?;
    session
        .writer
        .write_all(data.as_bytes())
        .and_then(|_| session.writer.flush())
        .map_err(|error| format!("Could not send that to the terminal: {error}"))
}

#[tauri::command]
pub fn terminal_resize(id: String, cols: u16, rows: u16) -> Result<(), String> {
    let open = sessions().lock().map_err(|_| "Terminal state is unavailable.".to_string())?;
    let session = open
        .get(&id)
        .ok_or_else(|| "This terminal has closed.".to_string())?;
    session
        .master
        .resize(clamp_size(cols, rows))
        .map_err(|error| format!("Could not resize the terminal: {error}"))
}

#[tauri::command]
pub fn terminal_close(id: String) -> Result<(), String> {
    let removed = sessions()
        .lock()
        .map_err(|_| "Terminal state is unavailable.".to_string())?
        .remove(&id);
    if let Some(mut session) = removed {
        let _ = session.child.kill();
    }
    Ok(())
}

/// Every shell ends with the app, so quitting never leaves one running.
pub fn close_all() {
    if let Ok(mut open) = sessions().lock() {
        for (_, mut session) in open.drain() {
            let _ = session.child.kill();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_cut_between_reads_is_joined_not_mangled() {
        let euro = "€".as_bytes(); // three bytes
        let mut buffer = vec![b'a', euro[0], euro[1]];
        assert_eq!(take_utf8(&mut buffer), "a");
        assert_eq!(buffer, vec![euro[0], euro[1]]);
        buffer.push(euro[2]);
        assert_eq!(take_utf8(&mut buffer), "€");
        assert!(buffer.is_empty());
    }

    #[test]
    fn broken_bytes_do_not_stall_the_terminal() {
        let mut buffer = vec![b'o', b'k', 0xFF, b'!'];
        let text = take_utf8(&mut buffer);
        assert!(text.starts_with("ok"));
        assert!(text.ends_with('!'));
        assert!(buffer.is_empty());
    }

    #[test]
    fn sizes_are_kept_in_a_sane_range() {
        let size = clamp_size(0, 0);
        assert_eq!((size.cols, size.rows), (10, 2));
        let size = clamp_size(120, 30);
        assert_eq!((size.cols, size.rows), (120, 30));
    }
}
