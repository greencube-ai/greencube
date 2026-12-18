//! Bridges GreenCube to a personal WhatsApp number via a bundled Node.js
//! helper process (`whatsapp-bridge/bridge.mjs`) speaking Baileys — the
//! actively-maintained reference implementation of WhatsApp's multi-device
//! protocol. There is no bot-token equivalent for WhatsApp: the only way to
//! receive messages without Meta's Business Cloud API (which requires a
//! public HTTPS webhook a PC-hosted app can't receive directly — see the
//! separate `commands::WhatsAppBusinessStatus` path for that) is linking as
//! a secondary device, exactly like WhatsApp Web/Desktop: scan a QR code
//! once, then it stays linked across restarts.
//!
//! Deliberately chat-only, with no `tools`/`actions` of the kind Telegram
//! agents get: unlike Telegram (a separate bot identity the owner claims by
//! messaging it first), this connection *is* the owner's own personal
//! number, so every incoming sender is someone else texting the owner
//! directly. There's no reliable way to tell "the owner, from another
//! device" apart from "anyone who has this number" over this transport, so
//! giving a WhatsApp agent read/write app access would hand it to whoever
//! has the owner's number, not just the owner. It gets the same
//! instructions-driven reply a human assistant answering that number would
//! give, nothing more.
//!
//! RUNTIME CAVEAT: release builds bundle the bridge and its JavaScript
//! dependencies, but still require Node.js 20+ on the PC. The launcher will
//! prefer a future bundled runtime under `whatsapp-bridge/runtime` and
//! otherwise resolves `node` from PATH. Startup is handshaken so a missing or
//! incompatible runtime is returned to the setup UI as an error.

use crate::no_window::NoConsoleWindow;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStderr, ChildStdin, Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::AppState;

const WHATSAPP_AGENTS_SETTING: &str = "pro.channel_agents.whatsapp";
const BRIDGE_STARTUP_TIMEOUT: Duration = Duration::from_secs(15);

/// Same two reply styles as Telegram (see `channel_agents::KNOWN_REPLY_STYLES`)
/// — duplicated rather than shared since this module doesn't otherwise
/// depend on channel_agents.rs and the list is one line long.
const KNOWN_REPLY_STYLES: &[&str] = &["standard", "expressive"];

const EXPRESSIVE_STAGES: &[&str] = &[
    "📖 Reading your message",
    "🧠 Thinking",
    "✍️ Writing a reply",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SavedWhatsappAgent {
    id: String,
    name: String,
    instructions: String,
    enabled: bool,
    #[serde(default)]
    reply_style: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct WhatsAppStatus {
    /// True once this device has ever completed pairing — persists across
    /// app restarts (checked against the auth files Baileys keeps on disk),
    /// even before the bridge process has been (re)started this session.
    pub linked: bool,
    /// True only while the bridge process is actually live right now.
    pub connected: bool,
    pub jid: Option<String>,
}

#[derive(Default)]
struct RuntimeInner {
    stdin: Option<Arc<Mutex<ChildStdin>>>,
    starting: bool,
    ready: bool,
    connected: bool,
    jid: Option<String>,
    histories: HashMap<String, VecDeque<(String, String)>>,
    pending_sends: HashMap<String, mpsc::Sender<Result<String, String>>>,
    startup_waiters: Vec<mpsc::Sender<Result<(), String>>>,
    /// Set when a logout is in flight — either the person clicked
    /// Disconnect, or the bridge reported the account was logged out from
    /// another device (the phone). Either way the on-disk session is now
    /// invalid. The actual deletion happens in `run_reader_loop` AFTER
    /// `child.wait()` confirms the Node process has fully exited — deleting
    /// it any earlier races the still-exiting process's open file handles
    /// on Windows and silently fails, leaving stale creds that make the
    /// next connect attempt loop on the same dead session forever.
    pending_logout: bool,
}

#[derive(Clone, Default)]
pub struct WhatsAppRuntime {
    inner: Arc<Mutex<RuntimeInner>>,
}

#[cfg(debug_assertions)]
fn development_bridge_script_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("whatsapp-bridge")
        .join("bridge.mjs")
}

fn bridge_script_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    // Development intentionally uses the editable source helper. Installed
    // builds use the bundled, dependency-inlined helper from Tauri resources;
    // never rely on the compile machine's absolute CARGO_MANIFEST_DIR in a
    // release binary.
    #[cfg(debug_assertions)]
    {
        let development = development_bridge_script_path();
        if development.is_file() {
            return Ok(development);
        }
    }

    let resource = app
        .path()
        .resource_dir()
        .map_err(|e| format!("Could not resolve GreenCube's resource directory: {e}"))?
        .join("whatsapp-bridge")
        .join("bridge.cjs");
    if resource.is_file() {
        Ok(resource)
    } else {
        Err(format!(
            "The WhatsApp bridge is missing from this install (expected {}). Reinstall or update GreenCube.",
            resource.display()
        ))
    }
}

fn bundled_node_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let resource_dir = app.path().resource_dir().ok()?;
    #[cfg(target_os = "windows")]
    let name = "node.exe";
    #[cfg(not(target_os = "windows"))]
    let name = "node";
    let candidate = resource_dir
        .join("whatsapp-bridge")
        .join("runtime")
        .join(name);
    candidate.is_file().then_some(candidate)
}

fn node_executable_path(app: &AppHandle) -> std::path::PathBuf {
    if let Some(path) = bundled_node_path(app) {
        return path;
    }
    if let Some(path) = std::env::var_os("NODE_BINARY").map(std::path::PathBuf::from) {
        if path.is_file() {
            return path;
        }
    }
    #[cfg(target_os = "macos")]
    {
        // GUI apps do not inherit PATH customizations from .zshrc/.zprofile.
        // Cover the standard Homebrew and system locations explicitly.
        for candidate in [
            "/opt/homebrew/bin/node",
            "/usr/local/bin/node",
            "/usr/bin/node",
        ] {
            let path = std::path::PathBuf::from(candidate);
            if path.is_file() {
                return path;
            }
        }
        if let Some(home) = std::env::var_os("HOME") {
            let volta = std::path::PathBuf::from(home).join(".volta/bin/node");
            if volta.is_file() {
                return volta;
            }
        }
    }
    std::path::PathBuf::from("node")
}

fn session_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let base = app
        .path()
        .app_data_dir().map(crate::data_dir_override)
        .map_err(|e| format!("Could not resolve the app data directory: {e}"))?;
    Ok(base.join("whatsapp-session"))
}

fn is_linked_on_disk(app: &AppHandle) -> bool {
    session_dir(app)
        .map(|dir| dir.join("creds.json").exists())
        .unwrap_or(false)
}

fn build_status(runtime: &WhatsAppRuntime, app: &AppHandle) -> WhatsAppStatus {
    let (connected, jid) = runtime
        .inner
        .lock()
        .map(|inner| (inner.connected, inner.jid.clone()))
        .unwrap_or((false, None));
    WhatsAppStatus {
        linked: connected || is_linked_on_disk(app),
        connected,
        jid,
    }
}

fn write_bridge_command(stdin: &Arc<Mutex<ChildStdin>>, value: Value) -> Result<(), String> {
    let mut guard = stdin
        .lock()
        .map_err(|e| format!("WhatsApp helper lock error: {e}"))?;
    writeln!(guard, "{value}").map_err(|e| format!("Could not reach the WhatsApp helper: {e}"))?;
    guard
        .flush()
        .map_err(|e| format!("Could not reach the WhatsApp helper: {e}"))
}

/// Sends a message and blocks (on a dedicated worker thread — never the
/// stdout reader thread, see `handle_bridge_event`) until the bridge
/// confirms it with the resulting message id, so the expressive-style
/// ticker has something to edit in place. Falls back to `None` on timeout
/// rather than hanging forever if the bridge never acks.
fn send_and_wait_for_id(
    runtime: &WhatsAppRuntime,
    stdin: &Arc<Mutex<ChildStdin>>,
    chat_id: &str,
    text: &str,
) -> Option<String> {
    let request_id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = mpsc::channel::<Result<String, String>>();
    if let Ok(mut inner) = runtime.inner.lock() {
        inner.pending_sends.insert(request_id.clone(), tx);
    }
    let ok = write_bridge_command(
        stdin,
        serde_json::json!({"cmd": "send", "chatId": chat_id, "text": text, "requestId": request_id}),
    )
    .is_ok();
    if !ok {
        if let Ok(mut inner) = runtime.inner.lock() {
            inner.pending_sends.remove(&request_id);
        }
        return None;
    }
    let result = rx.recv_timeout(Duration::from_secs(10));
    if let Ok(mut inner) = runtime.inner.lock() {
        // The event handler normally removes this first. Removing again is
        // harmless and prevents timed-out/error sends from accumulating.
        inner.pending_sends.remove(&request_id);
    }
    match result {
        Ok(Ok(message_id)) if !message_id.is_empty() => Some(message_id),
        _ => None,
    }
}

fn run_expressive_ticker(
    stdin: Arc<Mutex<ChildStdin>>,
    chat_id: String,
    message_id: String,
    stop: Arc<AtomicBool>,
) {
    let mut tick = 0usize;
    while !stop.load(Ordering::Relaxed) {
        let stage = EXPRESSIVE_STAGES[(tick / 3) % EXPRESSIVE_STAGES.len()];
        let dots = ".".repeat((tick % 3) + 1);
        let _ = write_bridge_command(
            &stdin,
            serde_json::json!({"cmd": "edit", "chatId": chat_id, "messageId": message_id, "text": format!("{stage}{dots}")}),
        );
        tick += 1;
        std::thread::sleep(Duration::from_millis(1_500));
    }
}

fn compact_history(history: &VecDeque<(String, String)>) -> String {
    history
        .iter()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|(user, assistant)| format!("User: {user}\nAssistant: {assistant}"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Handles exactly one incoming message end-to-end: looks up the single
/// enabled WhatsApp agent (there is at most one — see the module doc
/// comment on why WhatsApp can't support Telegram's per-bot multiplexing),
/// generates a reply with the same `generate_channel_agent_reply` Telegram
/// uses (with empty tool/action context — WhatsApp agents get neither),
/// and sends it back. Always runs on its own thread (spawned by
/// `handle_bridge_event`), never on the stdout-reader thread, because it
/// blocks on `send_and_wait_for_id`, whose reply only arrives via that same
/// reader thread — running this inline would deadlock the whole bridge.
struct WhatsAppWorkCompletion {
    app: AppHandle,
    coordinator: crate::work_queue::WorkCoordinator,
    ticket_id: String,
}

impl Drop for WhatsAppWorkCompletion {
    fn drop(&mut self) {
        let _ =
            crate::work_queue::complete_with_event(&self.app, &self.coordinator, &self.ticket_id);
    }
}

fn handle_incoming_message(
    app: &AppHandle,
    runtime: &WhatsAppRuntime,
    chat_id: String,
    from_name: String,
    text: String,
) {
    let Some(stdin) = runtime
        .inner
        .lock()
        .ok()
        .and_then(|inner| inner.stdin.clone())
    else {
        return;
    };

    let agent = {
        let state = app.state::<AppState>();
        let Ok(agents) = load_saved_agents(&state) else {
            return;
        };
        match agents.into_iter().find(|agent| agent.enabled) {
            Some(agent) => agent,
            None => return,
        }
    };
    let coordinator = app.state::<AppState>().work_queue.clone();
    let ticket_id = uuid::Uuid::new_v4().to_string();
    let snapshot = match crate::work_queue::enqueue_with_event(
        app,
        &coordinator,
        ticket_id.clone(),
        "agent",
        agent.id.clone(),
        agent.name.clone(),
        format!("WhatsApp reply for {from_name}"),
    ) {
        Ok(snapshot) => snapshot,
        Err(_) => return,
    };
    let queue_position = snapshot
        .items
        .iter()
        .find(|item| item.id == ticket_id)
        .map(|item| item.queue_position)
        .unwrap_or(1);
    if queue_position > 1 {
        let _ = write_bridge_command(
            &stdin,
            serde_json::json!({
                "cmd": "send",
                "chatId": chat_id,
                "text": format!("Queued at position {queue_position}. I’ll reply automatically.")
            }),
        );
    }
    if !matches!(
        coordinator.wait_for_turn(&ticket_id, None),
        Ok(crate::work_queue::WaitForTurnOutcome::Acquired)
    ) {
        return;
    }
    let _completion = WhatsAppWorkCompletion {
        app: app.clone(),
        coordinator,
        ticket_id,
    };

    let history_text = {
        let Ok(mut inner) = runtime.inner.lock() else {
            return;
        };
        let history = inner.histories.entry(chat_id.clone()).or_default();
        compact_history(history)
    };

    let expressive = agent.reply_style == "expressive";
    let placeholder_id = if expressive {
        send_and_wait_for_id(runtime, &stdin, &chat_id, "📖 Reading your message.")
    } else {
        None
    };
    let ticker = placeholder_id.as_ref().map(|message_id| {
        let stop = Arc::new(AtomicBool::new(false));
        let handle = {
            let stdin = stdin.clone();
            let chat_id = chat_id.clone();
            let message_id = message_id.clone();
            let stop = stop.clone();
            std::thread::spawn(move || run_expressive_ticker(stdin, chat_id, message_id, stop))
        };
        (stop, handle)
    });

    let reply = crate::commands::generate_channel_agent_reply(
        app,
        &agent.name,
        &agent.instructions,
        &from_name,
        &text,
        &history_text,
        "",
        "",
        expressive,
    );

    if let Some((stop, handle)) = ticker {
        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
    }

    let outgoing = match &reply {
        Ok(reply_text) => reply_text.clone(),
        Err(_) => "I couldn't answer that just now. Make sure GreenCube has a local model installed, then try again.".to_string(),
    };
    let sent = if let Some(message_id) = &placeholder_id {
        write_bridge_command(
            &stdin,
            serde_json::json!({"cmd": "edit", "chatId": chat_id, "messageId": message_id, "text": outgoing}),
        )
    } else {
        write_bridge_command(
            &stdin,
            serde_json::json!({"cmd": "send", "chatId": chat_id, "text": outgoing}),
        )
    };
    if sent.is_ok() {
        if let (Ok(reply_text), Ok(mut inner)) = (&reply, runtime.inner.lock()) {
            let history = inner.histories.entry(chat_id).or_default();
            history.push_back((text, reply_text.clone()));
            while history.len() > 6 {
                history.pop_front();
            }
        }
    }
}

fn handle_bridge_event(app: &AppHandle, runtime: &WhatsAppRuntime, value: &Value) {
    match value["type"].as_str().unwrap_or_default() {
        "ready" => {
            let waiters = if let Ok(mut inner) = runtime.inner.lock() {
                inner.starting = false;
                inner.ready = true;
                std::mem::take(&mut inner.startup_waiters)
            } else {
                Vec::new()
            };
            for waiter in waiters {
                let _ = waiter.send(Ok(()));
            }
        }
        "qr" => {
            if let Some(data_url) = value["dataUrl"].as_str() {
                let _ = app.emit("whatsapp-qr", data_url.to_string());
            }
        }
        "connected" => {
            if let Ok(mut inner) = runtime.inner.lock() {
                inner.connected = true;
                inner.jid = value["jid"].as_str().map(str::to_string);
            }
            let _ = app.emit("whatsapp-status", build_status(runtime, app));
        }
        "disconnected" => {
            let logged_out = value["reason"].as_str() == Some("logged_out");
            if let Ok(mut inner) = runtime.inner.lock() {
                inner.connected = false;
                // A logout reported FROM the bridge (e.g. unlinked from the
                // phone) invalidates the session the same way an explicit
                // Disconnect does — mark it so the post-exit cleanup in
                // `run_reader_loop` clears the now-dead creds instead of
                // leaving them for the next connect attempt to fail on.
                if logged_out {
                    inner.pending_logout = true;
                }
            }
            let _ = app.emit("whatsapp-status", build_status(runtime, app));
        }
        "sent" => {
            if let (Some(request_id), Some(message_id)) =
                (value["requestId"].as_str(), value["messageId"].as_str())
            {
                if let Ok(mut inner) = runtime.inner.lock() {
                    if let Some(tx) = inner.pending_sends.remove(request_id) {
                        let _ = tx.send(Ok(message_id.to_string()));
                    }
                }
            }
        }
        "error" => {
            let message = value["message"]
                .as_str()
                .unwrap_or("The WhatsApp helper reported an unknown error.")
                .to_string();
            let request_id = value["requestId"].as_str();
            let (pending_send, startup_waiters) = if let Ok(mut inner) = runtime.inner.lock() {
                let pending = request_id.and_then(|id| inner.pending_sends.remove(id));
                let waiters = if inner.ready {
                    Vec::new()
                } else {
                    inner.starting = false;
                    std::mem::take(&mut inner.startup_waiters)
                };
                (pending, waiters)
            } else {
                (None, Vec::new())
            };
            if let Some(pending) = pending_send {
                let _ = pending.send(Err(message.clone()));
            }
            for waiter in startup_waiters {
                let _ = waiter.send(Err(message.clone()));
            }
            let _ = app.emit("whatsapp-error", message);
        }
        "message" => {
            let chat_id = value["chatId"].as_str().unwrap_or_default().to_string();
            let from_name = value["fromName"].as_str().unwrap_or_default().to_string();
            let text = value["text"].as_str().unwrap_or_default().to_string();
            if chat_id.is_empty() || text.trim().is_empty() {
                return;
            }
            let app = app.clone();
            let runtime = runtime.clone();
            std::thread::spawn(move || {
                handle_incoming_message(&app, &runtime, chat_id, from_name, text)
            });
        }
        _ => {}
    }
}

fn run_reader_loop(
    app: AppHandle,
    runtime: WhatsAppRuntime,
    stdout: std::process::ChildStdout,
    stderr: ChildStderr,
    mut child: Child,
) {
    // Drain stderr concurrently so a noisy dependency cannot fill the pipe
    // and deadlock the helper. Keep only a short tail for useful startup
    // errors (missing package, syntax error, incompatible Node version).
    let stderr_tail = Arc::new(Mutex::new(VecDeque::<String>::new()));
    let stderr_tail_for_thread = stderr_tail.clone();
    let stderr_thread = std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Ok(mut tail) = stderr_tail_for_thread.lock() {
                tail.push_back(line);
                while tail.len() > 8 {
                    tail.pop_front();
                }
            }
        }
    });

    let reader = BufReader::new(stdout);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            handle_bridge_event(&app, &runtime, &value);
        }
    }
    // Blocks until the Node process has actually exited — only past this
    // point are its open file handles on the session directory guaranteed
    // released, which is why the stale-session cleanup below waits until
    // here rather than running right when a logout is requested.
    let exit_status = child.wait().ok();
    let _ = stderr_thread.join();
    let stderr_summary = stderr_tail
        .lock()
        .map(|tail| tail.iter().cloned().collect::<Vec<_>>().join("\n"))
        .unwrap_or_default();
    let exit_message = if stderr_summary.trim().is_empty() {
        match exit_status {
            Some(status) => format!("The WhatsApp helper exited ({status})."),
            None => "The WhatsApp helper exited unexpectedly.".to_string(),
        }
    } else {
        format!("The WhatsApp helper could not start: {stderr_summary}")
    };
    let should_clear_session = runtime
        .inner
        .lock()
        .map(|inner| inner.pending_logout)
        .unwrap_or(false);
    let (startup_waiters, pending_sends) = if let Ok(mut inner) = runtime.inner.lock() {
        inner.stdin = None;
        inner.starting = false;
        inner.ready = false;
        inner.connected = false;
        inner.jid = None;
        inner.pending_logout = false;
        (
            std::mem::take(&mut inner.startup_waiters),
            std::mem::take(&mut inner.pending_sends),
        )
    } else {
        (Vec::new(), HashMap::new())
    };
    for waiter in startup_waiters {
        let _ = waiter.send(Err(exit_message.clone()));
    }
    for (_, pending) in pending_sends {
        let _ = pending.send(Err(exit_message.clone()));
    }
    if should_clear_session {
        if let Ok(dir) = session_dir(&app) {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    let _ = app.emit("whatsapp-status", build_status(&runtime, &app));
}

fn fail_bridge_start(runtime: &WhatsAppRuntime, message: &str) {
    let waiters = if let Ok(mut inner) = runtime.inner.lock() {
        inner.stdin = None;
        inner.starting = false;
        inner.ready = false;
        std::mem::take(&mut inner.startup_waiters)
    } else {
        Vec::new()
    };
    for waiter in waiters {
        let _ = waiter.send(Err(message.to_string()));
    }
}

fn ensure_bridge_running(app: &AppHandle, runtime: &WhatsAppRuntime) -> Result<(), String> {
    let (startup_rx, should_spawn) = {
        let mut inner = runtime
            .inner
            .lock()
            .map_err(|e| format!("WhatsApp lock error: {e}"))?;
        if inner.ready {
            return Ok(());
        }
        let (tx, rx) = mpsc::channel();
        inner.startup_waiters.push(tx);
        if inner.starting || inner.stdin.is_some() {
            (rx, false)
        } else {
            inner.starting = true;
            (rx, true)
        }
    };

    if !should_spawn {
        return startup_rx
            .recv_timeout(BRIDGE_STARTUP_TIMEOUT)
            .map_err(|_| "The WhatsApp helper did not become ready in time.".to_string())?;
    }

    let script = match bridge_script_path(app) {
        Ok(script) => script,
        Err(message) => {
            fail_bridge_start(runtime, &message);
            return Err(message);
        }
    };
    let dir = match session_dir(app) {
        Ok(dir) => dir,
        Err(message) => {
            fail_bridge_start(runtime, &message);
            return Err(message);
        }
    };

    let node = node_executable_path(app);
    let mut child = match Command::new(&node).no_console_window()
        .arg(&script)
        .arg(&dir)
        .current_dir(script.parent().unwrap_or_else(|| std::path::Path::new(".")))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            let message = format!(
                "Could not start the WhatsApp helper with '{}'. Install Node.js 20 or newer, then try again: {error}",
                node.display()
            );
            fail_bridge_start(runtime, &message);
            return Err(message);
        }
    };

    let Some(stdin) = child.stdin.take() else {
        let _ = child.kill();
        let message = "The WhatsApp helper has no stdin.".to_string();
        fail_bridge_start(runtime, &message);
        return Err(message);
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let message = "The WhatsApp helper has no stdout.".to_string();
        fail_bridge_start(runtime, &message);
        return Err(message);
    };
    let Some(stderr) = child.stderr.take() else {
        let _ = child.kill();
        let message = "The WhatsApp helper has no stderr.".to_string();
        fail_bridge_start(runtime, &message);
        return Err(message);
    };

    if let Ok(mut inner) = runtime.inner.lock() {
        inner.stdin = Some(Arc::new(Mutex::new(stdin)));
    }

    let app_for_thread = app.clone();
    let runtime_for_thread = runtime.clone();
    std::thread::spawn(move || {
        run_reader_loop(app_for_thread, runtime_for_thread, stdout, stderr, child)
    });

    match startup_rx.recv_timeout(BRIDGE_STARTUP_TIMEOUT) {
        Ok(result) => result,
        Err(_) => {
            let stdin = runtime
                .inner
                .lock()
                .ok()
                .and_then(|inner| inner.stdin.clone());
            if let Some(stdin) = stdin {
                let _ = write_bridge_command(&stdin, serde_json::json!({"cmd": "shutdown"}));
            }
            Err("The WhatsApp helper did not become ready in time. Check that Node.js 20 or newer is installed and try again.".to_string())
        }
    }
}

fn load_saved_agents(state: &AppState) -> Result<Vec<SavedWhatsappAgent>, String> {
    let db = state.db.lock().map_err(|e| format!("DB lock error: {e}"))?;
    let raw = db
        .get_app_setting_value(WHATSAPP_AGENTS_SETTING)
        .map_err(|e| e.to_string())?;
    match raw {
        Some(raw) => serde_json::from_str(&raw).map_err(|e| e.to_string()),
        None => Ok(Vec::new()),
    }
}

fn save_saved_agents(state: &AppState, agents: &[SavedWhatsappAgent]) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("DB lock error: {e}"))?;
    let raw = serde_json::to_string(agents).map_err(|e| e.to_string())?;
    db.set_app_setting_value(WHATSAPP_AGENTS_SETTING, Some(&raw))
        .map_err(|e| e.to_string())
}

pub(crate) struct WhatsAppAutomationDeliveryTarget {
    runtime: WhatsAppRuntime,
    stdin: Arc<Mutex<ChildStdin>>,
    chat_id: String,
}

pub(crate) fn prepare_whatsapp_automation_delivery(
    state: &AppState,
    agent_id: Option<&str>,
) -> Result<WhatsAppAutomationDeliveryTarget, String> {
    let agent_id = agent_id
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Choose an active WhatsApp agent for this automation.".to_string())?;
    let agent = load_saved_agents(state)?
        .into_iter()
        .find(|agent| agent.id == agent_id)
        .ok_or_else(|| {
            "The selected WhatsApp delivery agent no longer exists. Edit the automation and choose another one."
                .to_string()
        })?;
    if !agent.enabled {
        return Err(
            "Turn on the selected WhatsApp agent before running this automation.".to_string(),
        );
    }
    let (stdin, chat_id) = {
        let inner = state
            .whatsapp
            .inner
            .lock()
            .map_err(|error| format!("WhatsApp state is unavailable: {error}"))?;
        if !inner.connected || !inner.ready {
            return Err(
                "Reconnect WhatsApp and wait for it to come online before running this automation."
                    .to_string(),
            );
        }
        let stdin = inner.stdin.clone().ok_or_else(|| {
            "The WhatsApp helper is not running. Reconnect WhatsApp and try again.".to_string()
        })?;
        let chat_id = inner.jid.clone().ok_or_else(|| {
            "WhatsApp has not reported your Message yourself address yet. Reconnect it and try again."
                .to_string()
        })?;
        (stdin, chat_id)
    };
    Ok(WhatsAppAutomationDeliveryTarget {
        runtime: state.whatsapp.clone(),
        stdin,
        chat_id,
    })
}

pub(crate) fn deliver_whatsapp_automation_output(
    target: WhatsAppAutomationDeliveryTarget,
    automation_name: &str,
    result: &str,
) -> Result<String, String> {
    let result = result.trim();
    if result.is_empty() {
        return Err("The automation produced no result to send to WhatsApp.".to_string());
    }
    let text = format!("{}\n\n{}", automation_name.trim(), result);
    send_and_wait_for_id(&target.runtime, &target.stdin, &target.chat_id, &text).ok_or_else(
        || {
            "WhatsApp did not confirm the automation message. Reconnect it and retry the run."
                .to_string()
        },
    )?;
    Ok("Message yourself".to_string())
}

#[tauri::command]
pub fn get_whatsapp_status(app: AppHandle, state: State<AppState>) -> WhatsAppStatus {
    build_status(&state.whatsapp, &app)
}

/// Starts the bridge process if it isn't already running. If this device
/// was linked before, Baileys reconnects from its saved auth files with no
/// QR needed; otherwise the caller should listen for the `whatsapp-qr`
/// event this emits once WhatsApp's servers hand back a code to scan.
#[tauri::command]
pub async fn connect_whatsapp(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<WhatsAppStatus, String> {
    let runtime = state.whatsapp.clone();
    let app_for_blocking = app.clone();
    let runtime_for_blocking = runtime.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ensure_bridge_running(&app_for_blocking, &runtime_for_blocking)
    })
    .await
    .map_err(|_| "The WhatsApp connection stopped unexpectedly.".to_string())??;
    Ok(build_status(&runtime, &app))
}

/// Requests a logout and reports the resulting status optimistically —
/// `linked`/`connected` go false immediately for the UI's sake, but the
/// on-disk session is only actually deleted once `run_reader_loop` observes
/// the bridge process has fully exited (see `RuntimeInner::pending_logout`).
/// If no bridge is running at all (nothing was ever connected this
/// session), there's no process to wait for, so the session directory —
/// if one exists on disk from a previous run — is removed right here.
#[tauri::command]
pub fn disconnect_whatsapp(
    app: AppHandle,
    state: State<AppState>,
) -> Result<WhatsAppStatus, String> {
    let runtime = state.whatsapp.clone();
    let stdin = {
        let mut inner = runtime
            .inner
            .lock()
            .map_err(|e| format!("WhatsApp lock error: {e}"))?;
        inner.connected = false;
        inner.jid = None;
        if inner.stdin.is_some() {
            inner.pending_logout = true;
        }
        inner.stdin.clone()
    };
    if let Some(stdin) = stdin {
        if let Ok(mut guard) = stdin.lock() {
            let _ = writeln!(guard, "{}", serde_json::json!({"cmd": "logout"}));
            let _ = guard.flush();
        }
    } else if let Ok(dir) = session_dir(&app) {
        let _ = std::fs::remove_dir_all(dir);
    }
    Ok(WhatsAppStatus {
        linked: false,
        connected: false,
        jid: None,
    })
}

#[tauri::command]
pub fn get_whatsapp_agent_statuses(
    state: State<AppState>,
) -> Result<Vec<crate::channel_agents::ChannelAgentStatus>, String> {
    let agents = load_saved_agents(&state)?;
    let connected = state
        .whatsapp
        .inner
        .lock()
        .map(|inner| inner.connected)
        .unwrap_or(false);
    Ok(agents
        .into_iter()
        .map(|agent| crate::channel_agents::ChannelAgentStatus {
            agent_id: agent.id,
            channel: "whatsapp".to_string(),
            running: agent.enabled && connected,
            connected,
            account_label: "WhatsApp".to_string(),
            access_mode: "owner".to_string(),
            owner_claimed: true,
            mode: "messaging".to_string(),
            workspace_path: None,
            pairing_code: None,
            status_message: if agent.enabled && connected {
                "WhatsApp agent is connected".to_string()
            } else if agent.enabled {
                "WhatsApp is reconnecting".to_string()
            } else {
                "Agent is off".to_string()
            },
        })
        .collect())
}

/// Turns this agent on and every other saved WhatsApp agent off — there's
/// exactly one linked number to answer on, so only one agent's instructions
/// can be "the" reply behavior at a time (see the module doc comment).
#[tauri::command]
pub fn start_whatsapp_agent(
    agent_id: String,
    name: String,
    instructions: String,
    reply_style: Option<String>,
    state: State<AppState>,
) -> Result<crate::channel_agents::ChannelAgentStatus, String> {
    let connected = state
        .whatsapp
        .inner
        .lock()
        .map(|inner| inner.connected)
        .unwrap_or(false);
    if !connected {
        return Err(
            "Connect WhatsApp and finish the QR link before turning on this agent.".to_string(),
        );
    }

    let mut agents = load_saved_agents(&state)?;
    let reply_style = reply_style
        .filter(|style| KNOWN_REPLY_STYLES.contains(&style.as_str()))
        .unwrap_or_else(|| "standard".to_string());
    for agent in agents.iter_mut() {
        agent.enabled = agent.id == agent_id;
    }
    if let Some(existing) = agents.iter_mut().find(|agent| agent.id == agent_id) {
        existing.name = name.trim().to_string();
        existing.instructions = instructions.trim().to_string();
        existing.reply_style = reply_style;
        existing.enabled = true;
    } else {
        agents.push(SavedWhatsappAgent {
            id: agent_id.clone(),
            name: name.trim().to_string(),
            instructions: instructions.trim().to_string(),
            enabled: true,
            reply_style,
        });
    }
    save_saved_agents(&state, &agents)?;

    Ok(crate::channel_agents::ChannelAgentStatus {
        agent_id,
        channel: "whatsapp".to_string(),
        running: true,
        connected,
        account_label: "WhatsApp".to_string(),
        access_mode: "owner".to_string(),
        owner_claimed: true,
        mode: "messaging".to_string(),
        workspace_path: None,
        pairing_code: None,
        status_message: "WhatsApp agent is connected".to_string(),
    })
}

#[tauri::command]
pub fn stop_whatsapp_agent(agent_id: String, state: State<AppState>) -> Result<(), String> {
    let mut agents = load_saved_agents(&state)?;
    if let Some(agent) = agents.iter_mut().find(|agent| agent.id == agent_id) {
        agent.enabled = false;
    }
    save_saved_agents(&state, &agents)
}

#[tauri::command]
pub fn delete_whatsapp_agent(agent_id: String, state: State<AppState>) -> Result<(), String> {
    let mut agents = load_saved_agents(&state)?;
    agents.retain(|agent| agent.id != agent_id);
    save_saved_agents(&state, &agents)
}

/// Reconnects automatically on app start if this device was linked before
/// and at least one WhatsApp agent is enabled — mirrors
/// `channel_agents::resume_saved_agents`'s warm-start behavior for Telegram.
pub fn resume_on_startup(app: AppHandle) {
    let state = app.state::<AppState>();
    let Ok(agents) = load_saved_agents(&state) else {
        return;
    };
    if !agents.iter().any(|agent| agent.enabled) {
        return;
    }
    if !is_linked_on_disk(&app) {
        return;
    }
    let runtime = state.whatsapp.clone();
    std::thread::spawn(move || {
        let _ = ensure_bridge_running(&app, &runtime);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_history_keeps_only_the_four_most_recent_turns() {
        let history = (1..=6)
            .map(|index| (format!("question {index}"), format!("answer {index}")))
            .collect::<VecDeque<_>>();

        let compact = compact_history(&history);

        assert!(!compact.contains("question 1"));
        assert!(!compact.contains("question 2"));
        assert!(compact.contains("question 3"));
        assert!(compact.contains("answer 6"));
    }

    #[test]
    fn failed_start_notifies_waiters_and_resets_runtime_state() {
        let runtime = WhatsAppRuntime::default();
        let (tx, rx) = mpsc::channel();
        {
            let mut inner = runtime.inner.lock().expect("runtime lock");
            inner.starting = true;
            inner.startup_waiters.push(tx);
        }

        fail_bridge_start(&runtime, "bridge failed");

        assert_eq!(
            rx.recv_timeout(Duration::from_millis(50))
                .expect("startup notification"),
            Err("bridge failed".to_string())
        );
        let inner = runtime.inner.lock().expect("runtime lock");
        assert!(!inner.starting);
        assert!(!inner.ready);
        assert!(inner.startup_waiters.is_empty());
    }

    #[test]
    fn older_saved_agents_deserialize_with_a_default_reply_style() {
        let agent: SavedWhatsappAgent = serde_json::from_str(
            r#"{"id":"a","name":"Agent","instructions":"Help","enabled":true}"#,
        )
        .expect("saved agent");

        assert_eq!(agent.reply_style, "");
    }
}
