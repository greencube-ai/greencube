//! GreenCube's model for other apps: a local server in OpenAI's chat format.
//!
//! Coding agents (OpenCode, Pi, Aider, Crush and the rest) talk to a model over
//! `POST /v1/chat/completions`. This serves the model GreenCube runs for the
//! chat, through the same engine path (the conversation kept in memory between
//! turns, the helper model writing ahead, the hardware rules), so an agent gets
//! the same speed the chat does. Each request is rendered with the model's own
//! template, tools included, and the reply is read back by that template's own
//! reader (llama.cpp's chat code, see `llama_cpp_2::chat_oai`): nothing here
//! knows any one model or its way of writing tool calls.
//!
//! Reachable only from this computer. Browsers are refused, so a web page cannot
//! use the model behind the person's back: any request that carries an `Origin`
//! header gets 403 (coding agents send none). One reply at a time, shared with
//! the chat through the model lock.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use llama_cpp_2::chat_oai::{ChatTemplates, OaiChat};
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::model::LlamaModel;
use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Manager};

use crate::commands::{self, AppState};
use crate::llm_text::{AddBos, ModelText};
use crate::inference::{self, ClientGrammar, ClientSampling, ClientTurn, StreamStop};

/// The port coding agents are set up with. Fixed, so their settings keep
/// working from one launch to the next; when another program holds it, the
/// next free port is used and the setup shows that one.
pub const DEFAULT_PORT: u16 = 8484;
/// The one model name the server answers to: whatever model GreenCube runs for
/// the chat. A name of a model the person switches later would break their
/// agent's settings; this one never changes.
pub const MODEL_ID: &str = "greencube";
const SETTING_KEY: &str = "model_server_on";
const MAX_HEADER_BYTES: usize = 64 * 1024;
/// Coding agents send whole files; 32 MB is far past any window a PC holds.
const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
/// A reply nobody capped stops here, so a looping model cannot write forever.
const DEFAULT_MAX_TOKENS: u32 = 8_192;

static PORT: AtomicU16 = AtomicU16::new(0);
static STOPPING: AtomicBool = AtomicBool::new(false);
/// The running model's templates, read once per model file.
static TEMPLATES: Mutex<Option<(String, ChatTemplates)>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize)]
pub struct ServerInfo {
    pub running: bool,
    pub port: u16,
    /// What an agent's settings need: `http://127.0.0.1:<port>/v1`.
    pub base_url: String,
    pub model: String,
}

fn info() -> ServerInfo {
    let port = PORT.load(Ordering::SeqCst);
    ServerInfo {
        running: port != 0,
        port,
        base_url: if port == 0 { String::new() } else { format!("http://127.0.0.1:{port}/v1") },
        model: MODEL_ID.to_string(),
    }
}

/// The model a request is answered with, lent for that one reply.
pub struct Served<'a> {
    pub backend: &'a LlamaBackend,
    pub model: &'a LlamaModel,
    pub n_ctx: u32,
    /// Names the model file: its templates are read once per file.
    pub file: &'a str,
}

/// Where the server gets its model. In the app, the one the chat runs; in a
/// probe (`examples/serve_model.rs`), one loaded from a file.
pub trait ModelHost: Send + Sync + 'static {
    /// Lends the model to `reply`, or says why there is none (shown to the client).
    fn lend(&self, reply: &mut dyn FnMut(&Served)) -> Result<(), String>;
}

/// The app's model for coding agents (`coding_agents::coding_model`): the one chosen
/// for coding, else the chat's own, loaded on first use. The model lock is held for
/// the reply, so the chat and agents take turns.
struct AppModel(AppHandle);

impl ModelHost for AppModel {
    fn lend(&self, reply: &mut dyn FnMut(&Served)) -> Result<(), String> {
        let state = self.0.state::<AppState>();
        let (path, _) = crate::coding_agents::coding_model(&state)
            .ok_or("No model is installed yet. Open GreenCube and download one first.")?;
        commands::ensure_model_loaded(&state.loaded, &path).map_err(|error| format!("The model could not be loaded: {error}"))?;
        let wanted = crate::inference::engine_wanted();
        let guard = state.loaded.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        drop(wanted);
        let loaded = guard
            .as_ref()
            .filter(|loaded| loaded.path() == path)
            .ok_or("The model changed while this request waited. Send it again.")?;
        reply(&Served { backend: loaded.backend(), model: loaded.model(), n_ctx: loaded.context_size(), file: &path });
        Ok(())
    }
}

/// Start serving (idempotent) and remember it for the next launch.
#[tauri::command]
pub fn model_server_start(app: AppHandle) -> Result<ServerInfo, String> {
    remember(&app, true);
    start(&app)
}

/// Stop serving and remember that too.
#[tauri::command]
pub fn model_server_stop(app: AppHandle) -> ServerInfo {
    remember(&app, false);
    stop();
    info()
}

#[tauri::command]
pub fn model_server_status() -> ServerInfo {
    info()
}

/// At launch: serve again if the person had it on.
pub fn start_if_remembered(app: &AppHandle) {
    let state = app.state::<AppState>();
    let on = state
        .db
        .lock()
        .ok()
        .and_then(|db| db.get_app_setting_value(SETTING_KEY).ok().flatten())
        .is_some_and(|value| value == "1");
    if on {
        if let Err(error) = start(app) {
            log::warn!("Model server did not start at launch: {error}");
        }
    }
}

fn remember(app: &AppHandle, on: bool) {
    let state = app.state::<AppState>();
    let saved = match state.db.lock() {
        Ok(db) => db.set_app_setting_value(SETTING_KEY, Some(if on { "1" } else { "0" })).map_err(|error| error.to_string()),
        Err(_) => Err("the settings are busy".to_string()),
    };
    if let Err(error) = saved {
        log::warn!("Could not save the model server setting: {error}");
    }
}

fn start(app: &AppHandle) -> Result<ServerInfo, String> {
    if PORT.load(Ordering::SeqCst) != 0 {
        return Ok(info());
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, DEFAULT_PORT))
        .or_else(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))
        .map_err(|error| format!("Could not open a port for coding agents: {error}"))?;
    let port = listener.local_addr().map_err(|error| error.to_string())?.port();
    STOPPING.store(false, Ordering::SeqCst);
    PORT.store(port, Ordering::SeqCst);
    let host: Arc<dyn ModelHost> = Arc::new(AppModel(app.clone()));
    std::thread::spawn(move || serve(listener, host));
    log::info!("Model server for coding agents on 127.0.0.1:{port}");
    Ok(info())
}

/// Answers on `listener` until `stop` (one thread per connection).
pub fn serve(listener: TcpListener, host: Arc<dyn ModelHost>) {
    for stream in listener.incoming() {
        if STOPPING.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else { continue };
        let host = Arc::clone(&host);
        std::thread::spawn(move || answer(host.as_ref(), stream));
    }
    log::info!("Model server stopped");
}

fn stop() {
    let port = PORT.swap(0, Ordering::SeqCst);
    if port != 0 {
        STOPPING.store(true, Ordering::SeqCst);
        // `accept` blocks: one last connection wakes the loop so it can end.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, port));
    }
}

// ---- HTTP: just enough of it, on this computer only -------------------------

struct Request {
    method: String,
    path: String,
    has_origin: bool,
    body: Vec<u8>,
}

fn read_request(stream: &TcpStream) -> Result<Request, (u16, &'static str)> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|_| (400, "Could not read the request."))?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_ascii_uppercase();
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/").to_string();
    let mut length = 0usize;
    let mut has_origin = false;
    let mut read = line.len();
    loop {
        let mut header = String::new();
        let n = reader.read_line(&mut header).map_err(|_| (400, "Could not read the request."))?;
        read += n;
        if read > MAX_HEADER_BYTES {
            return Err((431, "The request's headers are too large."));
        }
        let header = header.trim_end();
        if n == 0 || header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else { continue };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        match name.as_str() {
            "content-length" => length = value.parse().map_err(|_| (400, "Bad Content-Length."))?,
            "origin" => has_origin = true,
            "transfer-encoding" if value.eq_ignore_ascii_case("chunked") => {
                return Err((411, "Send the request with a Content-Length."));
            }
            _ => {}
        }
    }
    if length > MAX_BODY_BYTES {
        return Err((413, "The request is too large."));
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).map_err(|_| (400, "The request ended early."))?;
    Ok(Request { method, path, has_origin, body })
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        411 => "Length Required",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

fn send_json(stream: &mut TcpStream, status: u16, body: &Value) {
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reason(status),
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(body.as_bytes()));
    let _ = stream.flush();
}

fn send_error(stream: &mut TcpStream, status: u16, message: &str) {
    let kind = if status >= 500 { "server_error" } else { "invalid_request_error" };
    send_json(stream, status, &json!({ "error": { "message": message, "type": kind, "code": status } }));
}

/// A streamed reply: server-sent events in HTTP chunks.
struct EventStream<'a> {
    stream: &'a mut TcpStream,
    open: bool,
}

impl<'a> EventStream<'a> {
    fn begin(stream: &'a mut TcpStream) -> Self {
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n";
        let open = stream.write_all(head.as_bytes()).is_ok();
        Self { stream, open }
    }

    /// False once the client has gone: the reply then stops.
    fn send(&mut self, data: &str) -> bool {
        if !self.open {
            return false;
        }
        let event = format!("data: {data}\n\n");
        let chunk = format!("{:x}\r\n{event}\r\n", event.len());
        self.open = self.stream.write_all(chunk.as_bytes()).and_then(|_| self.stream.flush()).is_ok();
        self.open
    }

    fn end(mut self) {
        if self.send("[DONE]") {
            let _ = self.stream.write_all(b"0\r\n\r\n");
            let _ = self.stream.flush();
        }
    }
}

fn answer(host: &dyn ModelHost, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_nodelay(true);
    if STOPPING.load(Ordering::SeqCst) {
        return;
    }
    let request = match read_request(&stream) {
        Ok(request) => request,
        Err((status, message)) => return send_error(&mut stream, status, message),
    };
    if request.has_origin {
        return send_error(&mut stream, 403, "GreenCube's model is for apps on this computer, not web pages.");
    }
    match (request.method.as_str(), request.path.trim_end_matches('/')) {
        ("GET", "" | "/health" | "/v1") => send_json(&mut stream, 200, &json!({ "status": "ok", "model": MODEL_ID })),
        ("GET", "/v1/models") => send_json(
            &mut stream,
            200,
            &json!({ "object": "list", "data": [{ "id": MODEL_ID, "object": "model", "created": 0, "owned_by": "greencube" }] }),
        ),
        ("POST", "/v1/chat/completions" | "/chat/completions") => chat(host, &request.body, &mut stream),
        _ => send_error(&mut stream, 404, "Not found. GreenCube serves /v1/models and /v1/chat/completions."),
    }
    let _ = stream.shutdown(Shutdown::Both);
}

// ---- One chat completion ----------------------------------------------------

/// Returns the client's explicit thinking preference if specified, or `None`
/// when the client omitted thinking controls.
fn explicit_thinking_asked(request: &Value) -> Option<bool> {
    if let Some(on) = request.pointer("/chat_template_kwargs/enable_thinking").and_then(Value::as_bool) {
        return Some(on);
    }
    if let Some(on) = request.get("think").and_then(Value::as_bool) {
        return Some(on);
    }
    if let Some(effort) = request.get("reasoning_effort").and_then(Value::as_str) {
        return Some(!matches!(effort, "none" | "minimal"));
    }
    request
        .pointer("/reasoning/effort")
        .and_then(Value::as_str)
        .map(|e| !matches!(e, "none" | "minimal"))
}

/// Thinking costs every step of an agent's work its own wait, and on a laptop
/// that wait is long: it is on when the client asks for it, off otherwise.
#[cfg(test)]
fn thinking_asked(request: &Value) -> bool {
    explicit_thinking_asked(request).unwrap_or(false)
}

/// True when tool output reports a non-zero exit code (ignores `exit code 0`).
fn has_nonzero_exit_code(lower: &str) -> bool {
    for prefix in ["exit code ", "exit status "] {
        let mut rest = lower;
        while let Some(idx) = rest.find(prefix) {
            let after = rest[idx + prefix.len()..].trim_start();
            let digits: String = after
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '-')
                .collect();
            if let Ok(code) = digits.parse::<i32>() {
                if code != 0 {
                    return true;
                }
            }
            rest = &rest[idx + prefix.len()..];
        }
    }
    false
}

/// Detects whether a Gemma 4 tool-calling session is currently stuck (the last
/// two assistant tool calls repeated the exact same function+arguments, or the
/// immediately preceding tool result reported an error/failure).
fn tool_loop_needs_recovery(request: &Value) -> bool {
    let Some(messages) = request.get("messages").and_then(Value::as_array) else {
        return false;
    };
    // 1. Check if the very last message is a tool error/failure result.
    if let Some(last) = messages.last() {
        if last.get("role").and_then(Value::as_str) == Some("tool") {
            let body = last
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_ascii_lowercase();
            let trimmed = body.trim_start();
            if trimmed.starts_with("error:")
                || trimmed.starts_with("error ")
                || trimmed.contains("assertionerror")
                || trimmed.contains("oldstring not found")
                || trimmed.contains("command failed")
                || has_nonzero_exit_code(trimmed)
            {
                return true;
            }
        }
    }
    // 2. Check if the two most recent assistant tool calls are identical.
    let mut recent_sigs: Vec<String> = Vec::new();
    for msg in messages.iter().rev() {
        if msg.get("role").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let Some(calls) = msg.get("tool_calls").and_then(Value::as_array) else {
            continue;
        };
        if calls.is_empty() {
            continue;
        }
        let sig = calls
            .iter()
            .map(|c| {
                let name = c.pointer("/function/name").and_then(Value::as_str).unwrap_or("");
                let args = c.pointer("/function/arguments").and_then(Value::as_str).unwrap_or("");
                format!("{name}:{args}")
            })
            .collect::<Vec<_>>()
            .join("|");
        recent_sigs.push(sig);
        if recent_sigs.len() == 2 {
            break;
        }
    }
    recent_sigs.len() == 2 && recent_sigs[0] == recent_sigs[1]
}

/// Keep thinking OFF by default for fast tool steps (3–4x faster than always-on
/// thinking), but automatically engage Gemma 4's thought channel on recovery
/// turns when a tool call just repeated identically or returned an error.
/// Always honors an explicit client preference (`think`, `enable_thinking`,
/// `reasoning_effort`).
fn enable_thinking_for_request(request: &Value, model_path: &str) -> bool {
    if let Some(explicit) = explicit_thinking_asked(request) {
        return explicit;
    }
    let has_tools = request
        .get("tools")
        .and_then(Value::as_array)
        .is_some_and(|tools| !tools.is_empty());
    let lower = model_path.to_ascii_lowercase();
    let is_gemma4 = lower.contains("gemma-4") || lower.contains("gemma4");
    has_tools && is_gemma4 && tool_loop_needs_recovery(request)
}

/// How much an engine that thinks by levels does it here: the client's own level, the lowest when thinking is off (it
/// cannot be switched off while there are tools to choose from), and its maker's default otherwise. Only for the engine
/// this was measured on; the others keep on and off.
fn thinking_level(request: &Value, model_path: &str, enable_thinking: bool) -> Option<String> {
    if crate::models::ChatFormat::for_model_path(model_path) != crate::models::ChatFormat::Muse {
        return None;
    }
    if !enable_thinking {
        return Some("low".to_string());
    }
    request
        .get("reasoning_effort")
        .or_else(|| request.pointer("/reasoning/effort"))
        .and_then(Value::as_str)
        .filter(|level| matches!(*level, "low" | "medium" | "high" | "xhigh"))
        .map(str::to_string)
}

fn sampling_asked(request: &Value) -> ClientSampling {
    let number = |key: &str| request.get(key).and_then(Value::as_f64).map(|v| v as f32);
    ClientSampling {
        temperature: number("temperature"),
        top_p: number("top_p"),
        top_k: request.get("top_k").and_then(Value::as_i64).map(|v| v as i32),
        min_p: number("min_p"),
        presence_penalty: number("presence_penalty"),
    }
}

fn strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(one)) if !one.is_empty() => vec![one.clone()],
        Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

/// Where the first stop string starts in `text`, if one has been written.
fn first_stop(text: &str, stops: &[String]) -> Option<usize> {
    stops.iter().filter_map(|stop| text.find(stop.as_str())).min()
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// What has been sent of the reply so far, so each event carries only what is new.
#[derive(Default)]
struct Sent {
    content: String,
    reasoning: String,
    /// Per call: its id, whether its name went out, and how much of its arguments.
    calls: Vec<(String, bool, String)>,
}

/// Where the next request of this conversation will part from `prompt`: the end of its messages, before the opening the
/// template adds for the reply. An agent's next request repeats every message, then adds the reply and the tool's
/// result, so a checkpoint here leaves it only those to read. Engines that cannot rewind (Qwen3.5, any hybrid) depend
/// on it: without it every second request read the whole prompt again, ~10,700 tokens and about 160 s on the laptop.
fn next_request_parts_at<'a>(prompt: &'a str, generation_prompt: &str) -> Option<&'a str> {
    if generation_prompt.is_empty() {
        return None;
    }
    prompt.strip_suffix(generation_prompt)
}

/// The new part of `now` after `sent`, when `now` only grew. A reader may still
/// change its mind about text it has not closed (a tool call's first marks look
/// like words), so anything that did not simply grow waits for the final read.
fn grown<'a>(sent: &str, now: &'a str) -> Option<&'a str> {
    now.strip_prefix(sent).filter(|rest| !rest.is_empty())
}

/// The deltas that bring the client from `sent` to `message`.
fn deltas(message: &Value, sent: &mut Sent, finished: bool) -> Vec<Value> {
    let mut out = Vec::new();
    let reasoning = message.get("reasoning_content").and_then(Value::as_str).unwrap_or_default();
    if let Some(new) = grown(&sent.reasoning, reasoning) {
        out.push(json!({ "reasoning_content": new }));
        sent.reasoning = reasoning.to_string();
    }
    let content = message.get("content").and_then(Value::as_str).unwrap_or_default();
    if let Some(new) = grown(&sent.content, content) {
        out.push(json!({ "content": new }));
        sent.content = content.to_string();
    }
    let calls = message.get("tool_calls").and_then(Value::as_array).cloned().unwrap_or_default();
    for (index, call) in calls.iter().enumerate() {
        let name = call.pointer("/function/name").and_then(Value::as_str).unwrap_or_default();
        let arguments = call.pointer("/function/arguments").and_then(Value::as_str).unwrap_or_default();
        // A name is only sure once arguments have started (or the reply is done).
        if name.is_empty() || (arguments.is_empty() && !finished) {
            continue;
        }
        if sent.calls.len() <= index {
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4().simple()));
            sent.calls.push((id, false, String::new()));
        }
        let (id, named, args_sent) = &mut sent.calls[index];
        let new_args = grown(args_sent, arguments).map(str::to_string);
        if !*named {
            out.push(json!({ "tool_calls": [{ "index": index, "id": id, "type": "function",
                "function": { "name": name, "arguments": new_args.clone().unwrap_or_default() } }] }));
            *named = true;
        } else if let Some(new) = new_args.as_ref() {
            out.push(json!({ "tool_calls": [{ "index": index, "function": { "arguments": new } }] }));
        }
        if new_args.is_some() {
            *args_sent = arguments.to_string();
        }
    }
    out
}

fn chat(host: &dyn ModelHost, body: &[u8], stream: &mut TcpStream) {
    let request: Value = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => return send_error(stream, 400, &format!("The request is not valid JSON: {error}")),
    };
    if !request.get("messages").is_some_and(Value::is_array) {
        return send_error(stream, 400, "The request needs a messages list.");
    }
    let mut for_template = Map::new();
    for key in ["messages", "tools", "tool_choice", "parallel_tool_calls"] {
        if let Some(value) = request.get(key).filter(|v| !v.is_null()) {
            for_template.insert(key.to_string(), value.clone());
        }
    }
    let lent = host.lend(&mut |served| reply(served, &request, &for_template, stream));
    if let Err(error) = lent {
        send_error(stream, 503, &error);
    }
}

/// One reply with the lent model.
fn reply(served: &Served, request: &Value, base_template: &Map<String, Value>, stream: &mut TcpStream) {
    let model = served.model;
    let path = served.file.to_string();
    let mut for_template_map = base_template.clone();
    let enable_thinking = enable_thinking_for_request(request, &path);
    for_template_map.insert("enable_thinking".to_string(), Value::Bool(enable_thinking));
    if let Some(level) = thinking_level(request, &path, enable_thinking) {
        for_template_map.insert("reasoning_effort".to_string(), json!(level));
    }
    let for_template = Value::Object(for_template_map).to_string();
    let mut templates = TEMPLATES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if templates.as_ref().map_or(true, |(for_path, _)| *for_path != path) {
        *templates = None;
        match ChatTemplates::new(model) {
            Ok(read) => *templates = Some((path.clone(), read)),
            Err(error) => return send_error(stream, 500, &format!("This model's chat template could not be read: {error}")),
        }
    }
    let Some((_, read_templates)) = templates.as_ref() else { return };
    let (session, rendered) = match OaiChat::new(read_templates, model, &for_template) {
        Ok(pair) => pair,
        Err(error) => return send_error(stream, 400, &format!("This model's template could not take the request: {error}")),
    };
    drop(templates);
    let rendered: Value = serde_json::from_str(&rendered).unwrap_or_default();
    let mut prompt = rendered.get("prompt").and_then(Value::as_str).unwrap_or_default().to_string();
    let next_request_at = next_request_parts_at(&prompt, rendered.get("generation_prompt").and_then(Value::as_str).unwrap_or_default()).map(str::to_string);
    // Thinking off and no tools to choose from: the message is addressed to the person from the start. The template's
    // own reader reads the address too, so it is the first thing it gets.
    let has_tools = request.get("tools").and_then(Value::as_array).is_some_and(|tools| !tools.is_empty());
    let address = if enable_thinking || has_tools { "" } else { crate::models::answer_address(Some(model), &path, &prompt) };
    prompt.push_str(address);
    let mut stops = strings(rendered.get("stops"));
    stops.extend(strings(request.get("stop")));
    let grammar = rendered.get("grammar").and_then(Value::as_str).filter(|g| !g.trim().is_empty()).map(|grammar| ClientGrammar {
        grammar: grammar.to_string(),
        lazy: rendered.get("grammar_lazy").and_then(Value::as_bool).unwrap_or(false),
        trigger_patterns: strings(rendered.get("trigger_patterns")),
        trigger_tokens: rendered
            .get("trigger_tokens")
            .and_then(Value::as_array)
            .map(|tokens| tokens.iter().filter_map(Value::as_i64).map(|t| llama_cpp_2::token::LlamaToken::new(t as i32)).collect())
            .unwrap_or_default(),
    });
    let turn = ClientTurn { sampling: sampling_asked(&request), grammar };
    let max_tokens = request
        .get("max_completion_tokens")
        .or_else(|| request.get("max_tokens"))
        .and_then(Value::as_u64)
        .map(|n| n.clamp(1, u32::MAX as u64) as u32)
        .unwrap_or(DEFAULT_MAX_TOKENS);
    let streaming = request.get("stream").and_then(Value::as_bool).unwrap_or(false);
    let with_usage = request.pointer("/stream_options/include_usage").and_then(Value::as_bool).unwrap_or(false);
    let model_name = request.get("model").and_then(Value::as_str).unwrap_or(MODEL_ID).to_string();
    let id = format!("chatcmpl-{}", uuid::Uuid::new_v4().simple());
    let created = now_secs();
    let prompt_tokens = model.str_to_token(&prompt, AddBos::Always).map(|tokens| tokens.len()).unwrap_or(0);
    log::info!(
        "Model server: {} messages, {} tools, {prompt_tokens} prompt tokens, format {}",
        request["messages"].as_array().map_or(0, Vec::len),
        request.get("tools").and_then(Value::as_array).map_or(0, Vec::len),
        rendered.get("format").and_then(Value::as_str).unwrap_or("?")
    );

    let chunk = |delta: Value, finish: Option<&str>| {
        json!({ "id": id, "object": "chat.completion.chunk", "created": created, "model": model_name,
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] })
        .to_string()
    };
    let mut events = streaming.then(|| EventStream::begin(stream));
    if let Some(events) = events.as_mut() {
        events.send(&chunk(json!({ "role": "assistant", "content": "" }), None));
    }

    if let Some(head) = next_request_at {
        inference::next_message_parts_after(head);
    }

    let alive = AtomicBool::new(true);
    let mut text = address.to_string();
    let mut written = 0usize;
    let mut sent = Sent::default();
    let result = inference::generate_for_client(
        served.backend,
        model,
        &prompt,
        max_tokens,
        served.n_ctx,
        &turn,
        &|| alive.load(Ordering::Relaxed),
        |piece| {
            text.push_str(&piece);
            written += 1;
            if let Some(cut) = first_stop(&text, &stops) {
                text.truncate(cut);
                return false;
            }
            if let Some(events) = events.as_mut() {
                if let Ok(message) = session.parse(&text, true).and_then(|m| serde_json::from_str::<Value>(&m).map_err(|e| e.to_string())) {
                    for delta in deltas(&message, &mut sent, false) {
                        if !events.send(&chunk(delta, None)) {
                            alive.store(false, Ordering::Relaxed);
                            return false;
                        }
                    }
                }
            }
            true
        },
    );

    let stop = match result {
        Ok(stop) => stop,
        Err(error) => {
            log::warn!("Model server reply failed: {error}");
            match events {
                Some(mut events) => {
                    events.send(&json!({ "error": { "message": error.to_string(), "type": "server_error" } }).to_string());
                    events.end();
                }
                None => send_error(stream, 500, &error.to_string()),
            }
            return;
        }
    };
    if !alive.load(Ordering::Relaxed) {
        log::info!("Model server: the client left after {written} tokens");
        return;
    }
    let message: Value = session
        .parse(&text, false)
        .ok()
        .and_then(|m| serde_json::from_str(&m).ok())
        .unwrap_or_else(|| json!({ "role": "assistant", "content": text }));
    let has_calls = message.get("tool_calls").and_then(Value::as_array).is_some_and(|calls| !calls.is_empty());
    let finish = if has_calls {
        "tool_calls"
    } else if stop == StreamStop::Cap {
        "length"
    } else {
        "stop"
    };
    let usage = json!({ "prompt_tokens": prompt_tokens, "completion_tokens": written, "total_tokens": prompt_tokens + written });
    log::info!("Model server: {written} tokens, finish {finish}");

    match events {
        Some(mut events) => {
            for delta in deltas(&message, &mut sent, true) {
                events.send(&chunk(delta, None));
            }
            events.send(&chunk(json!({}), Some(finish)));
            if with_usage {
                events.send(
                    &json!({ "id": id, "object": "chat.completion.chunk", "created": created, "model": model_name, "choices": [], "usage": usage })
                        .to_string(),
                );
            }
            events.end();
        }
        None => {
            let mut reply = Map::new();
            reply.insert("role".into(), json!("assistant"));
            let content = message.get("content").and_then(Value::as_str).unwrap_or_default();
            reply.insert("content".into(), if content.is_empty() && has_calls { Value::Null } else { json!(content) });
            if let Some(reasoning) = message.get("reasoning_content").and_then(Value::as_str).filter(|r| !r.is_empty()) {
                reply.insert("reasoning_content".into(), json!(reasoning));
            }
            if has_calls {
                let calls: Vec<Value> = message["tool_calls"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|call| {
                        let id = call
                            .get("id")
                            .and_then(Value::as_str)
                            .filter(|id| !id.is_empty())
                            .map(str::to_string)
                            .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4().simple()));
                        json!({ "id": id, "type": "function", "function": call.get("function").cloned().unwrap_or_default() })
                    })
                    .collect();
                reply.insert("tool_calls".into(), Value::Array(calls));
            }
            send_json(
                stream,
                200,
                &json!({ "id": id, "object": "chat.completion", "created": created, "model": model_name,
                    "choices": [{ "index": 0, "message": Value::Object(reply), "finish_reason": finish }], "usage": usage }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_request_parts_where_the_reply_opens() {
        let prompt = "<|im_start|>user\nfix it<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n";
        let opening = "<|im_start|>assistant\n<think>\n\n</think>\n\n";
        assert_eq!(next_request_parts_at(prompt, opening), Some("<|im_start|>user\nfix it<|im_end|>\n"));
        // A template whose prompt does not end in the opening it reported gives no point to keep.
        assert_eq!(next_request_parts_at(prompt, "<start_of_turn>model\n"), None);
        // A template that reported no opening gives none either: the whole prompt is no parting point.
        assert_eq!(next_request_parts_at(prompt, ""), None);
    }

    #[test]
    fn thinking_levels_go_only_to_the_engine_that_has_them() {
        let glimmer = "C:/models/Muse-Glimmer-1.5-30B-UD-Q4_K_XL.gguf";
        assert_eq!(thinking_level(&json!({}), glimmer, false).as_deref(), Some("low"));
        assert_eq!(thinking_level(&json!({ "reasoning_effort": "high" }), glimmer, true).as_deref(), Some("high"));
        assert_eq!(thinking_level(&json!({ "reasoning": { "effort": "medium" } }), glimmer, true).as_deref(), Some("medium"));
        // A level its template refuses is left to the template's own default.
        assert_eq!(thinking_level(&json!({ "reasoning_effort": "max" }), glimmer, true), None);
        assert_eq!(thinking_level(&json!({ "reasoning_effort": "high" }), "C:/models/Qwen3.5-4B-Q4_K_M.gguf", true), None);
    }

    #[test]
    fn text_streams_only_as_it_grows() {
        let mut sent = Sent::default();
        let first = deltas(&json!({ "content": "Hel" }), &mut sent, false);
        assert_eq!(first, vec![json!({ "content": "Hel" })]);
        let more = deltas(&json!({ "content": "Hello" }), &mut sent, false);
        assert_eq!(more, vec![json!({ "content": "lo" })]);
        // A reader that takes words back (they were a tool call's first marks) sends nothing until it grows again.
        assert!(deltas(&json!({ "content": "He" }), &mut sent, false).is_empty());
    }

    #[test]
    fn a_tool_call_waits_for_its_arguments_then_streams_them() {
        let mut sent = Sent::default();
        let named_only = json!({ "tool_calls": [{ "id": "", "function": { "name": "rea", "arguments": "" } }] });
        assert!(deltas(&named_only, &mut sent, false).is_empty(), "a name without arguments may still be half written");
        let started = json!({ "tool_calls": [{ "id": "x1", "function": { "name": "read", "arguments": "{\"pa" } }] });
        let out = deltas(&started, &mut sent, false);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["tool_calls"][0]["function"]["name"], "read");
        assert_eq!(out[0]["tool_calls"][0]["id"], "x1");
        assert_eq!(out[0]["tool_calls"][0]["function"]["arguments"], "{\"pa");
        let done = json!({ "tool_calls": [{ "id": "x1", "function": { "name": "read", "arguments": "{\"path\":\"a\"}" } }] });
        let out = deltas(&done, &mut sent, true);
        assert_eq!(out, vec![json!({ "tool_calls": [{ "index": 0, "function": { "arguments": "th\":\"a\"}" } }] })]);
    }

    #[test]
    fn a_call_with_no_arguments_goes_out_when_the_reply_ends() {
        let mut sent = Sent::default();
        let message = json!({ "tool_calls": [{ "function": { "name": "list_files", "arguments": "" } }] });
        assert!(deltas(&message, &mut sent, false).is_empty());
        let out = deltas(&message, &mut sent, true);
        assert_eq!(out[0]["tool_calls"][0]["function"]["name"], "list_files");
        assert!(out[0]["tool_calls"][0]["id"].as_str().is_some_and(|id| id.starts_with("call_")));
    }

    #[test]
    fn stop_strings_cut_at_the_first() {
        let stops = vec!["</end>".to_string(), "STOP".to_string()];
        assert_eq!(first_stop("abc STOP def </end>", &stops), Some(4));
        assert_eq!(first_stop("abc", &stops), None);
    }

    #[test]
    fn thinking_is_off_unless_asked() {
        assert!(!thinking_asked(&json!({})));
        assert!(thinking_asked(&json!({ "reasoning_effort": "high" })));
        assert!(!thinking_asked(&json!({ "reasoning_effort": "none" })));
        assert!(thinking_asked(&json!({ "chat_template_kwargs": { "enable_thinking": true } })));
        assert!(!thinking_asked(&json!({ "think": false, "reasoning_effort": "high" })));
    }

    #[test]
    fn gemma4_enables_thinking_only_for_tool_loop_recovery() {
        let tools = json!([{ "type": "function", "function": { "name": "read" } }]);
        let normal_turn = json!({
            "tools": tools,
            "messages": [
                { "role": "user", "content": "Fix bug" },
                { "role": "assistant", "tool_calls": [{ "function": { "name": "read", "arguments": "{\"path\":\"a.js\"}" } }] },
                { "role": "tool", "content": "export const x = 1;" }
            ]
        });
        let repeated_call = json!({
            "tools": tools,
            "messages": [
                { "role": "user", "content": "Fix bug" },
                { "role": "assistant", "tool_calls": [{ "function": { "name": "read", "arguments": "{\"path\":\"a.js\"}" } }] },
                { "role": "tool", "content": "export const x = 1;" },
                { "role": "assistant", "tool_calls": [{ "function": { "name": "read", "arguments": "{\"path\":\"a.js\"}" } }] },
                { "role": "tool", "content": "export const x = 1;" }
            ]
        });
        let tool_error = json!({
            "tools": tools,
            "messages": [
                { "role": "user", "content": "Fix bug" },
                { "role": "assistant", "tool_calls": [{ "function": { "name": "edit", "arguments": "{}" } }] },
                { "role": "tool", "content": "Error: oldString not found in a.js" }
            ]
        });
        let explicit_off = json!({
            "tools": tools,
            "think": false,
            "messages": repeated_call["messages"].clone()
        });
        let gemma = "C:/models/gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf";
        let qwen = "C:/models/Qwen3.5-4B-Q4_K_M.gguf";

        assert!(!enable_thinking_for_request(&normal_turn, gemma), "normal turn stays fast");
        assert!(enable_thinking_for_request(&repeated_call, gemma), "repeated tool call engages thinking to break loop");
        assert!(enable_thinking_for_request(&tool_error, gemma), "tool error engages thinking to recover");
        assert!(!enable_thinking_for_request(&explicit_off, gemma), "explicit think:false is always respected");
        assert!(!enable_thinking_for_request(&repeated_call, qwen), "non-gemma models stay off unless asked");

        let ok_exit = json!({
            "tools": tools,
            "messages": [
                { "role": "user", "content": "Run tests" },
                { "role": "tool", "content": "Command completed with exit code 0" }
            ]
        });
        let fail_exit = json!({
            "tools": tools,
            "messages": [
                { "role": "user", "content": "Run tests" },
                { "role": "tool", "content": "Process finished with exit code 2" }
            ]
        });
        let explicit_template_off = json!({
            "tools": tools,
            "chat_template_kwargs": { "enable_thinking": false },
            "messages": [
                { "role": "user", "content": "Run tests" },
                { "role": "tool", "content": "Process finished with exit code 2" }
            ]
        });
        assert!(!enable_thinking_for_request(&ok_exit, gemma), "exit code 0 is success, not recovery");
        assert!(enable_thinking_for_request(&fail_exit, gemma), "non-zero exit code triggers recovery");
        assert!(!enable_thinking_for_request(&explicit_template_off, gemma), "explicit enable_thinking:false is never overridden");
    }
}
