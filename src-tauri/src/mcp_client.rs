//! MCP servers as connectors: any server that speaks the Model Context Protocol over stdio
//! (Notion, GitHub, Slack, a person's own) becomes a few actions in the agent's one shape
//! (see agent_core). The server runs on this PC as a child process; nothing goes through us.
//!
//! Stdio transport: newline-delimited JSON-RPC 2.0. `initialize`, then the
//! `notifications/initialized` notification, then `tools/list` and `tools/call`.
//!
//! Small engines never see a server's whole tool list (OpenClaw and AnythingLLM pass every
//! tool's raw schema, ~8K tokens): the code keeps the tools whose words a message shares and
//! the engine picks among those few, under a grammar.
//!
//! Trust: a server the person added is "Your own" until GreenCube has tested it ("Verified").
//! A tool that does not say it only reads asks first, whatever the trust (AnythingLLM
//! auto-approves scheduled jobs; we never do).

use crate::agent_core::{ActionSpec, Asks, Field, FieldKind, Risk};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// One server as the person set it up: `mcp.json` in the app's data folder, the same shape
/// MCP apps such as Cursor use, so a config copied from a server's README works.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct ServerConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    /// "verified" (tested by GreenCube) or "own" (anything else).
    #[serde(default)]
    pub trust: Option<String>,
}

/// `{"mcpServers": {"notion": {...}}}` (also accepts "servers").
pub fn read_config(text: &str) -> Result<Vec<(String, ServerConfig)>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("mcp.json does not read: {e}"))?;
    let servers = value.get("mcpServers").or_else(|| value.get("servers")).and_then(Value::as_object).ok_or("mcp.json has no mcpServers")?;
    servers
        .iter()
        .map(|(name, config)| serde_json::from_value::<ServerConfig>(config.clone()).map(|c| (name.clone(), c)).map_err(|e| format!("{name}: {e}")))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub schema: Value,
    pub read_only: bool,
}

pub struct Server {
    pub name: String,
    child: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<std::io::Result<String>>,
    next_id: u64,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One JSON-RPC message on one line: the stdio transport forbids newlines inside a message.
pub fn frame(message: &Value) -> String {
    let mut line = serde_json::to_string(message).unwrap_or_default();
    line.retain(|c| c != '\n' && c != '\r');
    line.push('\n');
    line
}

impl Server {
    /// Start the server and do the handshake. `timeout` bounds each answer.
    pub fn start(name: &str, config: &ServerConfig, timeout: Duration) -> Result<Self, String> {
        let mut command = Command::new(&config.command);
        command.args(&config.args).envs(&config.env).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = command.spawn().map_err(|e| format!("{name} did not start: {e}"))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);
        let (tx, lines) = mpsc::channel();
        std::thread::Builder::new()
            .name(format!("mcp-stdout-{name}"))
            .spawn(move || {
                let mut reader = stdout;
                loop {
                    let mut buf = String::new();
                    match reader.read_line(&mut buf) {
                        Ok(0) => break,
                        Ok(_) => {
                            if tx.send(Ok(buf)).is_err() {
                                break;
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(Err(e));
                            break;
                        }
                    }
                }
            })
            .map_err(|e| format!("{name}: reader thread failed: {e}"))?;
        let mut server = Server { name: name.to_string(), child, stdin, lines, next_id: 1 };
        server.request(
            "initialize",
            json!({ "protocolVersion": PROTOCOL_VERSION, "capabilities": {}, "clientInfo": { "name": "GreenCube", "version": env!("CARGO_PKG_VERSION") } }),
            timeout,
        )?;
        server.notify("notifications/initialized", json!({}))?;
        Ok(server)
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        let line = frame(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
        self.stdin.write_all(line.as_bytes()).and_then(|_| self.stdin.flush()).map_err(|e| e.to_string())
    }

    /// Send a request and read lines until its answer (skipping notifications and logs the
    /// server sends meanwhile).
    pub fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let line = frame(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        self.stdin.write_all(line.as_bytes()).and_then(|_| self.stdin.flush()).map_err(|e| format!("{}: {e}", self.name))?;
        let started = Instant::now();
        loop {
            let Some(remaining) = timeout.checked_sub(started.elapsed()) else {
                return Err(format!("{} did not answer in time", self.name));
            };
            let answer = match self.lines.recv_timeout(remaining) {
                Ok(Ok(line)) => line,
                Ok(Err(e)) => return Err(e.to_string()),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(format!("{} did not answer in time", self.name));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(format!("{} stopped", self.name));
                }
            };
            let Ok(message) = serde_json::from_str::<Value>(answer.trim()) else { continue };
            if message.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = message.get("error") {
                return Err(format!("{}: {}", self.name, error.get("message").and_then(Value::as_str).unwrap_or("error")));
            }
            return Ok(message.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    pub fn tools(&mut self, timeout: Duration) -> Result<Vec<Tool>, String> {
        let result = self.request("tools/list", json!({}), timeout)?;
        Ok(tools_from(&result))
    }

    /// Call a tool; the reply's text parts, joined. A tool error comes back as Err.
    pub fn call(&mut self, tool: &str, arguments: &Value, timeout: Duration) -> Result<String, String> {
        let result = self.request("tools/call", json!({ "name": tool, "arguments": arguments }), timeout)?;
        let text = text_of(&result);
        if result.get("isError").and_then(Value::as_bool) == Some(true) {
            Err(text)
        } else {
            Ok(text)
        }
    }
}

pub fn tools_from(result: &Value) -> Vec<Tool> {
    result
        .get("tools")
        .and_then(Value::as_array)
        .map(|tools| {
            tools
                .iter()
                .filter_map(|t| {
                    Some(Tool {
                        name: t.get("name")?.as_str()?.to_string(),
                        description: t.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
                        schema: t.get("inputSchema").cloned().unwrap_or(json!({})),
                        read_only: t.pointer("/annotations/readOnlyHint").and_then(Value::as_bool) == Some(true),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The text parts of a tool's reply, capped: the engine reads it on a small window.
pub fn text_of(result: &Value) -> String {
    let parts: Vec<&str> = result.get("content").and_then(Value::as_array).map(|c| c.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect()).unwrap_or_default();
    parts.join("\n").chars().take(6_000).collect()
}

/// A tool in the agent's shape: fields from its input schema, asks first unless it only reads.
/// The words that ask for it come from its name and description, for the engine's pick.
pub fn as_action(server: &str, tool: &Tool) -> ActionSpec {
    let required: Vec<&str> = tool.schema.get("required").and_then(Value::as_array).map(|r| r.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let fields = tool
        .schema
        .get("properties")
        .and_then(Value::as_object)
        .map(|props| {
            props
                .iter()
                .map(|(name, prop)| {
                    let kind = match prop.get("enum").and_then(Value::as_array) {
                        Some(options) => FieldKind::Choice(options.iter().filter_map(Value::as_str).map(str::to_string).collect()),
                        None => FieldKind::Text,
                    };
                    Field { name: name.clone(), kind, required: required.contains(&name.as_str()) }
                })
                .collect()
        })
        .unwrap_or_default();
    let words: Vec<String> = format!("{} {}", tool.name.replace(['_', '-'], " "), tool.description)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 3)
        .map(|w| crate::routing::normalize(w).trim().to_string())
        .collect();
    let title: String = if tool.description.is_empty() { tool.name.clone() } else { tool.description.split(['.', '\n']).next().unwrap_or(&tool.name).chars().take(80).collect() };
    ActionSpec {
        id: format!("mcp.{server}.{}", tool.name),
        connector: format!("mcp.{server}"),
        title,
        asks: Asks { hints: words, ..Default::default() },
        fields,
        risk: if tool.read_only { Risk::Read } else { Risk::Confirm },
    }
}

// ---------------------------------------------------------------------------------------------
// In the chat: servers started once and kept, their tools read once, and an action that changes
// something waiting for the person's "yes".

struct Running {
    server: Server,
    tools: Vec<Tool>,
}

static RUNNING: Mutex<Vec<(String, Running)>> = Mutex::new(Vec::new());

/// A change the person still has to say yes to: (server, tool, arguments, what it will do).
static WAITING: Mutex<Option<(String, String, Value, String)>> = Mutex::new(None);

const ANSWER_IN: Duration = Duration::from_secs(30);

/// Start the servers in `mcp.json` that are not running yet, and keep each one's tools.
pub fn start_all(config_text: &str) -> Vec<String> {
    let Ok(servers) = read_config(config_text) else { return Vec::new() };
    let mut problems = Vec::new();
    let Ok(mut running) = RUNNING.lock() else { return problems };
    running.retain(|(name, _)| servers.iter().any(|(n, _)| n == name));
    for (name, config) in servers {
        if running.iter().any(|(n, _)| *n == name) {
            continue;
        }
        match Server::start(&name, &config, ANSWER_IN).and_then(|mut server| server.tools(ANSWER_IN).map(|tools| (server, tools))) {
            Ok((server, tools)) => {
                log::info!("[mcp] {name}: {} tool(s)", tools.len());
                running.push((name, Running { server, tools }));
            }
            Err(error) => problems.push(error),
        }
    }
    problems
}

/// The tools of the running servers whose words a message shares, best first, at most `room`.
pub fn candidates(message: &str, room: usize) -> Vec<ActionSpec> {
    let asked: Vec<String> = message.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 3).map(|w| crate::routing::normalize(w).trim().to_string()).collect();
    let Ok(running) = RUNNING.lock() else { return Vec::new() };
    let mut scored: Vec<(usize, ActionSpec)> = running
        .iter()
        .flat_map(|(name, r)| r.tools.iter().map(move |t| as_action(name, t)))
        .map(|action| (asked.iter().filter(|w| action.asks.hints.contains(w)).count(), action))
        .filter(|(shared, _)| *shared >= 2)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().take(room.max(1)).map(|(_, a)| a).collect()
}

/// Run a tool now (it only reads), or keep it waiting for "yes" (it changes something).
/// The text is the reply.
pub fn act(action: &ActionSpec, form: &Value) -> Result<String, String> {
    let (server, tool) = split_id(&action.id).ok_or("unknown tool")?;
    if action.risk == Risk::Read {
        return call_running(&server, &tool, form);
    }
    let shown: Vec<String> = form.as_object().map(|o| o.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| format!("{k}: {}", v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect()).unwrap_or_default();
    let plan = format!("{} ({server}), with {}", action.title, if shown.is_empty() { "nothing filled in".to_string() } else { shown.join("; ") });
    if let Ok(mut waiting) = WAITING.lock() {
        *waiting = Some((server, tool, form.clone(), plan.clone()));
    }
    Ok(format!("I'm about to: {plan}. Say \"yes\" to do it, or tell me what to change."))
}

/// "yes" / "sí" / "do it" right after a waiting change: run it. None when nothing waits or the
/// message is something else (the change is then dropped, never run later by surprise).
pub fn answer_to_waiting(message: &str) -> Option<Result<String, String>> {
    let waiting = WAITING.lock().ok()?.take()?;
    let plain = crate::routing::normalize(message);
    let words: Vec<&str> = plain.split_whitespace().collect();
    const YES: &[&str] = &["yes", "yeah", "yep", "si", "sip", "vale", "ok", "okay", "dale", "do", "go", "sure", "claro", "endavant", "fes", "hazlo"];
    if words.is_empty() || words.len() > 4 || !words.iter().all(|w| YES.contains(w) || ["it", "lo", "ho", "please", "pls", "porfa"].contains(w)) {
        log::info!("[mcp] a waiting change was dropped: the next message was something else");
        return None;
    }
    let (server, tool, form, plan) = waiting;
    Some(call_running(&server, &tool, &form).map(|text| format!("Done: {plan}.\n\n{text}")))
}

fn split_id(id: &str) -> Option<(String, String)> {
    let rest = id.strip_prefix("mcp.")?;
    let (server, tool) = rest.split_once('.')?;
    Some((server.to_string(), tool.to_string()))
}

fn call_running(server: &str, tool: &str, form: &Value) -> Result<String, String> {
    let mut running = RUNNING.lock().map_err(|_| "busy".to_string())?;
    let (_, r) = running.iter_mut().find(|(n, _)| n == server).ok_or_else(|| format!("{server} is not running"))?;
    let arguments: Value = form.as_object().map(|o| Value::Object(o.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect())).unwrap_or(json!({}));
    r.server.call(tool, &arguments, ANSWER_IN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_copied_from_a_readme_reads() {
        let text = r#"{"mcpServers": {"notion": {"command": "npx", "args": ["-y", "@notionhq/notion-mcp-server"], "env": {"NOTION_TOKEN": "x"}}}}"#;
        let servers = read_config(text).unwrap();
        assert_eq!(servers[0].0, "notion");
        assert_eq!(servers[0].1.args, vec!["-y", "@notionhq/notion-mcp-server"]);
        assert!(read_config("{}").is_err());
    }

    #[test]
    fn one_message_is_one_line() {
        let line = frame(&json!({"jsonrpc": "2.0", "id": 1, "method": "x", "params": {"text": "a\nb"}}));
        assert_eq!(line.matches('\n').count(), 1, "{line}");
        assert!(line.contains("a\\nb"), "the newline inside a string stays escaped");
    }

    #[test]
    fn a_tool_becomes_an_action_that_asks_first_unless_it_only_reads() {
        let result = json!({"tools": [
            {"name": "create_page", "description": "Create a page in a Notion database. Returns its URL.", "inputSchema": {"type": "object", "properties": {"title": {"type": "string"}, "status": {"type": "string", "enum": ["todo", "done"]}}, "required": ["title"]}},
            {"name": "search", "description": "Search pages", "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}}}, "annotations": {"readOnlyHint": true}}
        ]});
        let tools = tools_from(&result);
        let create = as_action("notion", &tools[0]);
        assert_eq!(create.id, "mcp.notion.create_page");
        assert_eq!(create.risk, Risk::Confirm);
        assert_eq!(create.title, "Create a page in a Notion database");
        assert!(create.fields.iter().any(|f| f.name == "title" && f.required));
        assert!(create.fields.iter().any(|f| f.name == "status" && f.kind == FieldKind::Choice(vec!["todo".into(), "done".into()])));
        assert!(create.asks.hints.contains(&"notion".to_string()));
        assert_eq!(as_action("notion", &tools[1]).risk, Risk::Read);
        assert_eq!(text_of(&json!({"content": [{"type": "text", "text": "ok"}, {"type": "image"}]})), "ok");
        assert_eq!(split_id("mcp.notion.create_page"), Some(("notion".into(), "create_page".into())));
    }

    #[test]
    fn a_change_waits_for_yes_and_anything_else_drops_it() {
        *WAITING.lock().unwrap() = Some(("notion".into(), "create_page".into(), json!({"title": "x"}), "Create a page".into()));
        assert!(answer_to_waiting("actually make it about biology").is_none());
        assert!(WAITING.lock().unwrap().is_none(), "dropped, never run later");
        assert!(answer_to_waiting("yes").is_none(), "nothing waits now");
    }
}
