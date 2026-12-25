//! The formats coding agents speak to a model, on top of the one the model server works in.
//!
//! OpenAI's chat format is what `model_server` reads and writes. Some agents only speak one of two others: OpenAI's
//! newer Responses format (`/v1/responses`) or the Messages format (`/v1/messages`). Here a request in any of them
//! becomes a chat request, and the reply goes back in the format it was asked in, whole or as events. Only
//! translation: no model, no network, nothing about any one agent or model.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Chat,
    Responses,
    Messages,
}

impl Format {
    /// The format an address is asked in.
    pub fn at(path: &str) -> Option<Self> {
        match path {
            "/v1/chat/completions" | "/chat/completions" => Some(Self::Chat),
            "/v1/responses" | "/responses" => Some(Self::Responses),
            "/v1/messages" | "/messages" => Some(Self::Messages),
            _ => None,
        }
    }
}

/// What the reply needs to know about the request's tools: chat has one flat list of functions, the Responses format
/// also has groups of tools and tools that take plain text instead of arguments.
#[derive(Default, Debug)]
pub struct Tools {
    group: HashMap<String, String>,
    plain_text: Vec<String>,
}

/// The one argument a plain text tool gets in the chat format.
const PLAIN_TEXT: &str = "input";
/// A picture in a request: the server reads text only, and the model should know something was there.
const PICTURE: &str = "[A picture was here. This model server reads text only.]";

fn text_of(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// The words in a message's content: a text, or a list of parts.
fn words(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| match part.get("type").and_then(Value::as_str).unwrap_or_default() {
                "image" | "input_image" | "image_url" => Some(PICTURE.to_string()),
                "tool_reference" => Some(format!("Tool ready to use: {}", text_of(part, "tool_name"))),
                _ => part.get("text").and_then(Value::as_str).map(str::to_string),
            })
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        _ => String::new(),
    }
}

/// The chat messages being put together. Templates want one system message at the start and turns that alternate,
/// while these formats send a turn in pieces and instructions in several places.
#[derive(Default)]
struct Chat {
    system: Vec<String>,
    messages: Vec<Value>,
}

impl Chat {
    /// Instructions before the model's first turn belong at the start, where they also stay the same from request to
    /// request. Later ones are said where they came, as the user's side of the chat.
    fn instructions(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        if self.messages.iter().any(|message| message["role"] == "assistant") {
            self.user(text);
        } else {
            self.system.push(text);
        }
    }

    fn user(&mut self, text: String) {
        if text.is_empty() {
            return;
        }
        match self.messages.last_mut() {
            Some(last) if last["role"] == "user" => {
                last["content"] = json!(format!("{}\n\n{text}", last["content"].as_str().unwrap_or_default()));
            }
            _ => self.messages.push(json!({ "role": "user", "content": text })),
        }
    }

    /// The model's turn being put together: the last message when it is the model's, a new one otherwise.
    fn model(&mut self) -> &mut Map<String, Value> {
        if self.messages.last().is_none_or(|last| last["role"] != "assistant") {
            self.messages.push(json!({ "role": "assistant", "content": "" }));
        }
        self.messages.last_mut().and_then(Value::as_object_mut).expect("an assistant message was just put there")
    }

    fn model_says(&mut self, key: &str, text: &str) {
        if text.is_empty() {
            return;
        }
        let turn = self.model();
        let so_far = turn.get(key).and_then(Value::as_str).unwrap_or_default();
        let joined = if so_far.is_empty() { text.to_string() } else { format!("{so_far}\n\n{text}") };
        turn.insert(key.to_string(), json!(joined));
    }

    fn model_calls(&mut self, id: String, name: String, arguments: String) {
        let call = json!({ "id": id, "type": "function", "function": { "name": name, "arguments": arguments } });
        let calls = self.model().entry("tool_calls").or_insert_with(|| json!([]));
        if let Some(calls) = calls.as_array_mut() {
            calls.push(call);
        }
    }

    fn tool_answers(&mut self, id: String, text: String) {
        self.messages.push(json!({ "role": "tool", "tool_call_id": id, "content": text }));
    }

    fn into_messages(self) -> Vec<Value> {
        let mut out = Vec::with_capacity(self.messages.len() + 1);
        if !self.system.is_empty() {
            out.push(json!({ "role": "system", "content": self.system.join("\n\n") }));
        }
        out.extend(self.messages);
        out
    }
}

fn function(name: &str, description: &str, parameters: Value) -> Value {
    json!({ "type": "function", "function": { "name": name, "description": description, "parameters": parameters } })
}

fn no_arguments() -> Value {
    json!({ "type": "object", "properties": {} })
}

/// The request in the chat format, and what its reply needs to know about the tools.
pub fn into_chat(format: Format, request: Value) -> Result<(Value, Tools), String> {
    match format {
        Format::Chat if request.get("messages").is_some_and(Value::is_array) => Ok((request, Tools::default())),
        Format::Messages if request.get("messages").is_some_and(Value::is_array) => Ok((messages_into_chat(&request), Tools::default())),
        // The rest of the chat would be on the server that wrote the earlier reply. This one keeps none, and a model that
        // answers without it has forgotten everything said before.
        Format::Responses if ["previous_response_id", "conversation"].iter().any(|key| request.get(*key).is_some_and(|id| !id.is_null())) => {
            Err("GreenCube keeps no earlier replies: send the whole conversation in input, without previous_response_id or conversation.".to_string())
        }
        Format::Responses if request.get("input").is_some() => Ok(responses_into_chat(&request)),
        Format::Responses => Err("The request needs an input.".to_string()),
        _ => Err("The request needs a messages list.".to_string()),
    }
}

/// The settings that only change their name, or keep it.
fn carry(from: &Value, to: &mut Map<String, Value>, names: &[(&str, &str)]) {
    for (theirs, ours) in names {
        if let Some(value) = from.get(*theirs).filter(|value| !value.is_null()) {
            to.insert(ours.to_string(), value.clone());
        }
    }
}

/// A line some agents put before their instructions, for their own servers' books ("x-...-header: ..."). It changes
/// from request to request, and a prompt that changes at its start is read again from its start.
fn is_header_line(text: &str) -> bool {
    text.starts_with("x-") && !text.contains('\n') && text.split_once(':').is_some_and(|(name, _)| name.ends_with("-header"))
}

fn messages_into_chat(request: &Value) -> Value {
    let mut chat = Chat::default();
    match request.get("system") {
        Some(Value::Array(blocks)) => {
            blocks.iter().map(|block| text_of(block, "text")).filter(|text| !is_header_line(text)).for_each(|text| chat.instructions(text));
        }
        system => chat.instructions(words(system)),
    }
    let mut fetched: Vec<String> = Vec::new();
    for message in request["messages"].as_array().into_iter().flatten() {
        let content = message.get("content");
        let role = message.get("role").and_then(Value::as_str).unwrap_or("user");
        let Some(blocks) = content.and_then(Value::as_array).filter(|_| role != "system") else {
            match role {
                "assistant" => chat.model_says("content", &words(content)),
                "system" => chat.instructions(words(content)),
                _ => chat.user(words(content)),
            }
            continue;
        };
        for block in blocks {
            match block.get("type").and_then(Value::as_str).unwrap_or_default() {
                "tool_use" => {
                    let input = block.get("input").cloned().unwrap_or_else(|| json!({}));
                    chat.model_calls(text_of(block, "id"), text_of(block, "name"), input.to_string());
                }
                "tool_result" => {
                    let parts = block.get("content").and_then(Value::as_array).into_iter().flatten();
                    fetched.extend(parts.filter_map(|part| part.get("tool_name").and_then(Value::as_str)).map(str::to_string));
                    let said = words(block.get("content"));
                    let failed = block.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                    let marked = failed && !said.trim_start().to_ascii_lowercase().starts_with("error");
                    chat.tool_answers(text_of(block, "tool_use_id"), if marked { format!("Error: {said}") } else { said });
                }
                "thinking" => chat.model_says("reasoning_content", &text_of(block, "thinking")),
                _ if role == "assistant" => chat.model_says("content", &text_of(block, "text")),
                _ => chat.user(words(Some(&json!([block])))),
            }
        }
    }

    let mut out = Map::new();
    out.insert("messages".into(), Value::Array(chat.into_messages()));
    carry(
        request,
        &mut out,
        &[("model", "model"), ("stream", "stream"), ("max_tokens", "max_tokens"), ("temperature", "temperature"), ("top_p", "top_p"), ("top_k", "top_k"), ("stop_sequences", "stop")],
    );
    // "adaptive" leaves the choice to the server, which has its own rule for agents.
    match request.pointer("/thinking/type").and_then(Value::as_str) {
        Some("enabled") => out.insert("think".into(), json!(true)),
        Some("disabled") => out.insert("think".into(), json!(false)),
        _ => None,
    };
    let choice = request.pointer("/tool_choice/type").and_then(Value::as_str).unwrap_or("auto");
    let only = request.pointer("/tool_choice/name").and_then(Value::as_str).filter(|_| choice == "tool");
    // A tool marked to load later is one the model has not been shown yet: it counts once a result has named it. One
    // without a schema runs on the format's own servers.
    let tools: Vec<Value> = request
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|tool| tool.get("input_schema").is_some())
        .filter(|tool| tool.get("defer_loading") != Some(&json!(true)) || fetched.contains(&text_of(tool, "name")))
        .filter(|tool| only.is_none_or(|name| text_of(tool, "name") == name))
        .map(|tool| function(&text_of(tool, "name"), &text_of(tool, "description"), tool["input_schema"].clone()))
        .collect();
    if !tools.is_empty() {
        out.insert("tools".into(), Value::Array(tools));
        out.insert("tool_choice".into(), json!(match choice {
            "any" | "tool" => "required",
            "none" => "none",
            _ => "auto",
        }));
    }
    Value::Object(out)
}

fn responses_into_chat(request: &Value) -> (Value, Tools) {
    let mut chat = Chat::default();
    chat.instructions(text_of(request, "instructions"));
    if let Some(text) = request["input"].as_str() {
        chat.user(text.to_string());
    }
    for item in request["input"].as_array().into_iter().flatten() {
        match item.get("type").and_then(Value::as_str).unwrap_or("message") {
            "message" => match item.get("role").and_then(Value::as_str).unwrap_or("user") {
                "system" | "developer" => chat.instructions(words(item.get("content"))),
                "assistant" => chat.model_says("content", &words(item.get("content"))),
                _ => chat.user(words(item.get("content"))),
            },
            "function_call" => chat.model_calls(text_of(item, "call_id"), text_of(item, "name"), text_of(item, "arguments")),
            "custom_tool_call" => {
                let arguments = json!({ PLAIN_TEXT: text_of(item, "input") }).to_string();
                chat.model_calls(text_of(item, "call_id"), text_of(item, "name"), arguments);
            }
            "function_call_output" | "custom_tool_call_output" => chat.tool_answers(text_of(item, "call_id"), words(item.get("output"))),
            "reasoning" => {
                let thought = words(item.get("content"));
                chat.model_says("reasoning_content", &if thought.is_empty() { words(item.get("summary")) } else { thought });
            }
            _ => {}
        }
    }

    let mut out = Map::new();
    out.insert("messages".into(), Value::Array(chat.into_messages()));
    carry(
        request,
        &mut out,
        &[("model", "model"), ("stream", "stream"), ("max_output_tokens", "max_tokens"), ("temperature", "temperature"), ("top_p", "top_p"), ("parallel_tool_calls", "parallel_tool_calls")],
    );
    if let Some(effort) = request.pointer("/reasoning/effort").filter(|effort| effort.is_string()) {
        out.insert("reasoning_effort".into(), effort.clone());
    }
    let choice = request.get("tool_choice");
    let only = choice.and_then(|choice| choice.get("name")).and_then(Value::as_str);
    let mut known = Tools::default();
    let mut tools = Vec::new();
    for tool in request.get("tools").and_then(Value::as_array).into_iter().flatten() {
        if tool["type"] == "namespace" {
            for inner in tool.get("tools").and_then(Value::as_array).into_iter().flatten() {
                known.group.insert(text_of(inner, "name"), text_of(tool, "name"));
                tools.extend(responses_tool(inner, &mut known));
            }
        } else {
            tools.extend(responses_tool(tool, &mut known));
        }
    }
    tools.retain(|tool| only.is_none_or(|name| tool.pointer("/function/name").and_then(Value::as_str) == Some(name)));
    if !tools.is_empty() {
        out.insert("tools".into(), Value::Array(tools));
        let choice = if only.is_some() { json!("required") } else { choice.filter(|choice| choice.is_string()).cloned().unwrap_or(json!("auto")) };
        out.insert("tool_choice".into(), choice);
    }
    (Value::Object(out), known)
}

/// One tool in the chat format. None for the kinds that run on the format's own servers, such as web search.
fn responses_tool(tool: &Value, known: &mut Tools) -> Option<Value> {
    let name = text_of(tool, "name");
    let description = text_of(tool, "description");
    match tool.get("type").and_then(Value::as_str)? {
        "function" => {
            let parameters = tool.get("parameters").filter(|p| p.is_object()).cloned().unwrap_or_else(no_arguments);
            Some(function(&name, &description, parameters))
        }
        "custom" => {
            // What the text must look like comes as a grammar of its own: the model gets to read it.
            let rules = tool.pointer("/format/definition").and_then(Value::as_str).unwrap_or_default();
            let description = if rules.is_empty() { description } else { format!("{description}\n\nThe text follows this grammar:\n{rules}") };
            known.plain_text.push(name.clone());
            let parameters = json!({ "type": "object", "properties": { PLAIN_TEXT: { "type": "string" } }, "required": [PLAIN_TEXT] });
            Some(function(&name, &description, parameters))
        }
        _ => None,
    }
}

/// How a reply ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Finish {
    Said,
    Calls,
    /// The reply's length limit cut it.
    Cut,
}

/// One server-sent event: its name, in the formats that name them, and its data.
#[derive(Debug, PartialEq)]
pub struct Event {
    pub name: Option<String>,
    pub data: String,
}

/// A part of the reply that has been opened: words, thoughts or a call.
struct Part {
    kind: Kind,
    id: String,
    name: String,
    text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Thought,
    Words,
    Call,
}

/// Writes one reply in the format it was asked in. It is fed the chat format's deltas, in order.
pub struct Reply {
    format: Format,
    id: String,
    model: String,
    created: u64,
    prompt_tokens: usize,
    /// The chat format sends the token counts of a streamed reply only when asked.
    counts_asked: bool,
    tools: Tools,
    /// Every part so far; the last one is open.
    parts: Vec<Part>,
    events: u64,
}

fn new_id(prefix: &str) -> String {
    format!("{prefix}{}", uuid::Uuid::new_v4().simple())
}

impl Reply {
    pub fn new(format: Format, model: String, created: u64, prompt_tokens: usize, counts_asked: bool, tools: Tools) -> Self {
        let id = new_id(match format {
            Format::Chat => "chatcmpl-",
            Format::Responses => "resp_",
            Format::Messages => "msg_",
        });
        Self { format, id, model, created, prompt_tokens, counts_asked, tools, parts: Vec::new(), events: 0 }
    }

    fn chunk(&self, delta: Value, finish: Option<&str>) -> Event {
        let data = json!({ "id": self.id, "object": "chat.completion.chunk", "created": self.created, "model": self.model,
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] });
        Event { name: None, data: data.to_string() }
    }

    /// An event of the two formats that name them; the Responses format also numbers them.
    fn named(&mut self, name: &str, mut data: Value) -> Event {
        data["type"] = json!(name);
        if self.format == Format::Responses {
            data["sequence_number"] = json!(self.events);
            self.events += 1;
        }
        Event { name: Some(name.to_string()), data: data.to_string() }
    }

    fn counts(&self, written: usize) -> Value {
        let (read, total) = (self.prompt_tokens, self.prompt_tokens + written);
        match self.format {
            Format::Chat => json!({ "prompt_tokens": read, "completion_tokens": written, "total_tokens": total }),
            Format::Messages => json!({ "input_tokens": read, "output_tokens": written }),
            Format::Responses => json!({ "input_tokens": read, "input_tokens_details": { "cached_tokens": 0 }, "output_tokens": written,
                "output_tokens_details": { "reasoning_tokens": 0 }, "total_tokens": total }),
        }
    }

    /// The Responses format's own picture of the whole reply.
    fn response(&self, status: &str, output: Vec<Value>, counts: Value) -> Value {
        let cut = if status == "incomplete" { json!({ "reason": "max_output_tokens" }) } else { Value::Null };
        json!({ "id": self.id, "object": "response", "created_at": self.created, "status": status, "model": self.model, "output": output,
            "error": null, "incomplete_details": cut, "usage": counts })
    }

    /// Before the first word.
    pub fn open(&mut self) -> Vec<Event> {
        match self.format {
            Format::Chat => vec![self.chunk(json!({ "role": "assistant", "content": "" }), None)],
            Format::Messages => {
                let message = json!({ "id": self.id, "type": "message", "role": "assistant", "model": self.model, "content": [],
                    "stop_reason": null, "stop_sequence": null, "usage": self.counts(0) });
                vec![self.named("message_start", json!({ "message": message }))]
            }
            Format::Responses => {
                let response = self.response("in_progress", Vec::new(), Value::Null);
                vec![self.named("response.created", json!({ "response": response })), self.named("response.in_progress", json!({ "response": response }))]
            }
        }
    }

    /// Says that the reply is still coming, in a way every client of the format accepts and nobody sees: agents close a
    /// connection that stays silent, and a long first question takes minutes to read on a slow PC.
    pub fn still_coming(&mut self) -> Vec<Event> {
        match self.format {
            Format::Chat => vec![self.chunk(json!({}), None)],
            Format::Messages => vec![self.named("ping", json!({}))],
            Format::Responses => {
                let response = self.response("in_progress", Vec::new(), Value::Null);
                vec![self.named("response.in_progress", json!({ "response": response }))]
            }
        }
    }

    /// One delta of the chat format, in this reply's format.
    pub fn delta(&mut self, delta: Value) -> Vec<Event> {
        if self.format == Format::Chat {
            return vec![self.chunk(delta, None)];
        }
        let mut out = Vec::new();
        if let Some(text) = delta.get("reasoning_content").and_then(Value::as_str) {
            self.grow(Kind::Thought, text, &mut out);
        }
        if let Some(text) = delta.get("content").and_then(Value::as_str) {
            self.grow(Kind::Words, text, &mut out);
        }
        for call in delta.get("tool_calls").and_then(Value::as_array).into_iter().flatten() {
            if let Some(name) = call.pointer("/function/name").and_then(Value::as_str) {
                let id = text_of(call, "id");
                self.begin(Kind::Call, if id.is_empty() { new_id("call_") } else { id }, name.to_string(), &mut out);
            }
            let arguments = call.pointer("/function/arguments").and_then(Value::as_str).unwrap_or_default();
            if self.parts.last().is_some_and(|part| part.kind == Kind::Call) {
                self.add(arguments, &mut out);
            }
        }
        out
    }

    fn grow(&mut self, kind: Kind, text: &str, out: &mut Vec<Event>) {
        if text.is_empty() {
            return;
        }
        if self.parts.last().is_none_or(|part| part.kind != kind) {
            let id = new_id(if kind == Kind::Thought { "rs_" } else { "msg_" });
            self.begin(kind, id, String::new(), out);
        }
        self.add(text, out);
    }

    fn begin(&mut self, kind: Kind, id: String, name: String, out: &mut Vec<Event>) {
        self.close_part(out);
        self.parts.push(Part { kind, id, name, text: String::new() });
        let index = self.parts.len() - 1;
        if self.format == Format::Messages {
            let block = match &self.parts[index] {
                Part { kind: Kind::Thought, .. } => json!({ "type": "thinking", "thinking": "", "signature": "" }),
                Part { kind: Kind::Words, .. } => json!({ "type": "text", "text": "" }),
                Part { id, name, .. } => json!({ "type": "tool_use", "id": id, "name": name, "input": {} }),
            };
            out.push(self.named("content_block_start", json!({ "index": index, "content_block": block })));
            return;
        }
        let item = self.item(&self.parts[index], false);
        let item_id = item["id"].clone();
        out.push(self.named("response.output_item.added", json!({ "output_index": index, "item": item })));
        if kind == Kind::Words {
            let part = json!({ "type": "output_text", "text": "", "annotations": [] });
            out.push(self.named("response.content_part.added", json!({ "item_id": item_id, "output_index": index, "content_index": 0, "part": part })));
        }
    }

    fn add(&mut self, text: &str, out: &mut Vec<Event>) {
        if text.is_empty() {
            return;
        }
        let index = self.parts.len() - 1;
        self.parts[index].text.push_str(text);
        let kind = self.parts[index].kind;
        if self.format == Format::Messages {
            let delta = match kind {
                Kind::Thought => json!({ "type": "thinking_delta", "thinking": text }),
                Kind::Words => json!({ "type": "text_delta", "text": text }),
                Kind::Call => json!({ "type": "input_json_delta", "partial_json": text }),
            };
            out.push(self.named("content_block_delta", json!({ "index": index, "delta": delta })));
            return;
        }
        // A plain text tool's words are inside its arguments: they go out whole, when the call is closed.
        if self.is_plain_text(&self.parts[index]) {
            return;
        }
        let item_id = self.item(&self.parts[index], false)["id"].clone();
        let (name, mut data) = match kind {
            Kind::Thought => ("response.reasoning_text.delta", json!({ "content_index": 0 })),
            Kind::Words => ("response.output_text.delta", json!({ "content_index": 0, "logprobs": [] })),
            Kind::Call => ("response.function_call_arguments.delta", json!({})),
        };
        data["item_id"] = item_id;
        data["output_index"] = json!(index);
        data["delta"] = json!(text);
        out.push(self.named(name, data));
    }

    fn close_part(&mut self, out: &mut Vec<Event>) {
        let Some(part) = self.parts.last() else { return };
        let index = self.parts.len() - 1;
        if self.format == Format::Messages {
            out.push(self.named("content_block_stop", json!({ "index": index })));
            return;
        }
        let item = self.item(part, true);
        let place = json!({ "item_id": item["id"], "output_index": index });
        let with = |more: Value| {
            let mut data = place.clone();
            for (key, value) in more.as_object().into_iter().flatten() {
                data[key] = value.clone();
            }
            data
        };
        let (kind, plain, text) = (part.kind, self.is_plain_text(part), part.text.clone());
        match kind {
            Kind::Thought => out.push(self.named("response.reasoning_text.done", with(json!({ "content_index": 0, "text": text })))),
            Kind::Words => {
                out.push(self.named("response.output_text.done", with(json!({ "content_index": 0, "text": text, "logprobs": [] }))));
                out.push(self.named("response.content_part.done", with(json!({ "content_index": 0, "part": item["content"][0] }))));
            }
            Kind::Call if plain => {
                out.push(self.named("response.custom_tool_call_input.delta", with(json!({ "delta": item["input"] }))));
                out.push(self.named("response.custom_tool_call_input.done", with(json!({ "input": item["input"] }))));
            }
            Kind::Call => out.push(self.named("response.function_call_arguments.done", with(json!({ "name": item["name"], "arguments": text })))),
        }
        out.push(self.named("response.output_item.done", json!({ "output_index": index, "item": item })));
    }

    fn is_plain_text(&self, part: &Part) -> bool {
        part.kind == Kind::Call && self.tools.plain_text.contains(&part.name)
    }

    /// A part as an item of the Responses format, or a block of the Messages format.
    fn item(&self, part: &Part, done: bool) -> Value {
        if self.format == Format::Messages {
            return match part.kind {
                Kind::Thought => json!({ "type": "thinking", "thinking": part.text, "signature": "" }),
                Kind::Words => json!({ "type": "text", "text": part.text }),
                Kind::Call => {
                    let input = serde_json::from_str::<Value>(&part.text).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
                    json!({ "type": "tool_use", "id": part.id, "name": part.name, "input": input })
                }
            };
        }
        let status = if done { "completed" } else { "in_progress" };
        match part.kind {
            Kind::Thought => {
                let content = if done { json!([{ "type": "reasoning_text", "text": part.text }]) } else { json!([]) };
                json!({ "id": part.id, "type": "reasoning", "summary": [], "content": content })
            }
            Kind::Words => {
                let content = if done { json!([{ "type": "output_text", "text": part.text, "annotations": [] }]) } else { json!([]) };
                json!({ "id": part.id, "type": "message", "status": status, "role": "assistant", "content": content })
            }
            Kind::Call if self.is_plain_text(part) => {
                let input = serde_json::from_str::<Value>(&part.text).map(|arguments| text_of(&arguments, PLAIN_TEXT)).unwrap_or_default();
                json!({ "id": format!("ctc_{}", part.id), "type": "custom_tool_call", "status": status, "call_id": part.id, "name": part.name, "input": input })
            }
            Kind::Call => {
                let mut item = json!({ "id": format!("fc_{}", part.id), "type": "function_call", "status": status, "call_id": part.id,
                    "name": part.name, "arguments": if done { part.text.as_str() } else { "" } });
                if let Some(group) = self.tools.group.get(&part.name) {
                    item["namespace"] = json!(group);
                }
                item
            }
        }
    }

    fn items(&self) -> Vec<Value> {
        self.parts.iter().map(|part| self.item(part, true)).collect()
    }

    /// After the last word.
    pub fn close(&mut self, finish: Finish, written: usize) -> Vec<Event> {
        let mut out = Vec::new();
        let counts = self.counts(written);
        match self.format {
            Format::Chat => {
                out.push(self.chunk(json!({}), Some(chat_finish(finish))));
                if self.counts_asked {
                    let data = json!({ "id": self.id, "object": "chat.completion.chunk", "created": self.created, "model": self.model, "choices": [], "usage": counts });
                    out.push(Event { name: None, data: data.to_string() });
                }
                out.push(Event { name: None, data: "[DONE]".to_string() });
            }
            Format::Messages => {
                self.close_part(&mut out);
                let ended = json!({ "delta": { "stop_reason": messages_finish(finish), "stop_sequence": null }, "usage": counts });
                out.push(self.named("message_delta", ended));
                out.push(self.named("message_stop", json!({})));
            }
            Format::Responses => {
                self.close_part(&mut out);
                let status = if finish == Finish::Cut { "incomplete" } else { "completed" };
                let response = self.response(status, self.items(), counts);
                out.push(self.named(&format!("response.{status}"), json!({ "response": response })));
            }
        }
        out
    }

    /// When the reply fails after it was opened.
    pub fn fail(&mut self, message: &str) -> Vec<Event> {
        match self.format {
            Format::Chat => vec![
                Event { name: None, data: json!({ "error": { "message": message, "type": "server_error" } }).to_string() },
                Event { name: None, data: "[DONE]".to_string() },
            ],
            Format::Messages => vec![self.named("error", json!({ "error": { "type": "api_error", "message": message } }))],
            Format::Responses => {
                let mut response = self.response("failed", self.items(), Value::Null);
                response["error"] = json!({ "code": "server_error", "message": message });
                vec![self.named("response.failed", json!({ "response": response }))]
            }
        }
    }

    /// The whole reply at once. `message` is the chat format's assistant message.
    pub fn whole(mut self, message: Value, finish: Finish, written: usize) -> Value {
        let counts = self.counts(written);
        if self.format == Format::Chat {
            return json!({ "id": self.id, "object": "chat.completion", "created": self.created, "model": self.model,
                "choices": [{ "index": 0, "message": message, "finish_reason": chat_finish(finish) }], "usage": counts });
        }
        self.delta(message);
        if self.format == Format::Responses {
            let status = if finish == Finish::Cut { "incomplete" } else { "completed" };
            return self.response(status, self.items(), counts);
        }
        json!({ "id": self.id, "type": "message", "role": "assistant", "model": self.model, "content": self.items(),
            "stop_reason": messages_finish(finish), "stop_sequence": null, "usage": counts })
    }
}

fn chat_finish(finish: Finish) -> &'static str {
    match finish {
        Finish::Said => "stop",
        Finish::Calls => "tool_calls",
        Finish::Cut => "length",
    }
}

fn messages_finish(finish: Finish) -> &'static str {
    match finish {
        Finish::Said => "end_turn",
        Finish::Calls => "tool_use",
        Finish::Cut => "max_tokens",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(events: &[Event]) -> Vec<Value> {
        events.iter().map(|event| serde_json::from_str(&event.data).unwrap()).collect()
    }

    fn kinds(events: &[Event]) -> Vec<String> {
        events.iter().map(|event| event.name.clone().unwrap_or_default()).collect()
    }

    /// The deltas of a reply that thinks, speaks and calls two tools.
    fn a_full_reply(reply: &mut Reply) -> Vec<Event> {
        let mut out = reply.open();
        for delta in [
            json!({ "reasoning_content": "Look " }),
            json!({ "reasoning_content": "first." }),
            json!({ "content": "I read " }),
            json!({ "content": "both." }),
            json!({ "tool_calls": [{ "index": 0, "id": "a1", "type": "function", "function": { "name": "open", "arguments": "{\"file\":" } }] }),
            json!({ "tool_calls": [{ "index": 0, "function": { "arguments": "\"x.rs\"}" } }] }),
            json!({ "tool_calls": [{ "index": 1, "id": "a2", "type": "function", "function": { "name": "patch", "arguments": "{\"input\":\"+ line\"}" } }] }),
        ] {
            out.extend(reply.delta(delta));
        }
        out.extend(reply.close(Finish::Calls, 9));
        out
    }

    #[test]
    fn a_messages_request_becomes_one_chat() {
        let request = json!({
            "model": "m", "max_tokens": 50, "stream": true, "stop_sequences": ["END"], "thinking": { "type": "adaptive" },
            "system": [{ "type": "text", "text": "x-some-billing-header: v=1; h=a3f;" }, { "type": "text", "text": "Be brief." }],
            "messages": [
                { "role": "user", "content": [{ "type": "text", "text": "Tidy up" }, { "type": "image", "source": {} }] },
                { "role": "system", "content": [{ "type": "text", "text": "The folder is /w." }] },
                { "role": "assistant", "content": [
                    { "type": "thinking", "thinking": "Where?", "signature": "" }, { "type": "text", "text": "Looking." },
                    { "type": "tool_use", "id": "t1", "name": "list", "input": { "dir": "/w" } }
                ] },
                { "role": "user", "content": [
                    { "type": "tool_result", "tool_use_id": "t1", "is_error": true, "content": [{ "type": "text", "text": "no such folder" }] },
                    { "type": "text", "text": "Try /v" }
                ] },
                { "role": "system", "content": "Night mode is on." }
            ],
            "tools": [{ "name": "list", "description": "Lists", "input_schema": { "type": "object" } }, { "type": "web_search_1", "name": "web" }]
        });
        let (chat, _) = into_chat(Format::Messages, request).unwrap();
        let roles: Vec<&str> = chat["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "tool", "user"]);
        assert_eq!(chat["messages"][0]["content"], "Be brief.\n\nThe folder is /w.");
        assert_eq!(chat["messages"][1]["content"], format!("Tidy up\n\n{PICTURE}"));
        assert_eq!(chat["messages"][2]["reasoning_content"], "Where?");
        assert_eq!(chat["messages"][2]["tool_calls"][0]["function"]["arguments"], "{\"dir\":\"/w\"}");
        assert_eq!(chat["messages"][3], json!({ "role": "tool", "tool_call_id": "t1", "content": "Error: no such folder" }));
        assert_eq!(chat["messages"][4]["content"], "Try /v\n\nNight mode is on.");
        assert_eq!(chat["tools"].as_array().unwrap().len(), 1);
        assert_eq!((&chat["max_tokens"], &chat["stop"], &chat["tool_choice"]), (&json!(50), &json!(["END"]), &json!("auto")));
        assert!(chat.get("think").is_none(), "adaptive is not a choice the person made");
    }

    #[test]
    fn the_start_of_the_prompt_stays_the_same_from_turn_to_turn() {
        let ask = |header: &str, more: Vec<Value>| {
            let mut messages = vec![json!({ "role": "user", "content": "Hi" }), json!({ "role": "system", "content": "Rules" })];
            messages.extend(more);
            let request = json!({ "system": [{ "type": "text", "text": header }, { "type": "text", "text": "You help." }], "messages": messages });
            into_chat(Format::Messages, request).unwrap().0["messages"].as_array().unwrap().clone()
        };
        let first = ask("x-a-header: n=1", vec![]);
        let second = ask("x-a-header: n=2", vec![json!({ "role": "assistant", "content": "Hello" }), json!({ "role": "user", "content": "Go on" })]);
        assert_eq!(first[..], second[..first.len()]);
    }

    #[test]
    fn a_tool_to_load_later_counts_once_a_result_named_it() {
        let tools = json!([{ "name": "send", "input_schema": { "type": "object" }, "defer_loading": true }]);
        let without = json!({ "messages": [{ "role": "user", "content": "Hi" }], "tools": tools });
        assert!(into_chat(Format::Messages, without).unwrap().0.get("tools").is_none());
        let named = json!({ "messages": [
            { "role": "assistant", "content": [{ "type": "tool_use", "id": "s", "name": "find", "input": {} }] },
            { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "s", "content": [{ "type": "tool_reference", "tool_name": "send" }] }] }
        ], "tools": tools });
        let chat = into_chat(Format::Messages, named).unwrap().0;
        assert_eq!(chat["tools"][0]["function"]["name"], "send");
        assert_eq!(chat["messages"][1]["content"], "Tool ready to use: send");
    }

    #[test]
    fn a_responses_request_becomes_one_chat() {
        let request = json!({
            "model": "m", "stream": true, "max_output_tokens": 70, "reasoning": { "effort": "low" }, "instructions": "Be kind.",
            "input": [
                { "type": "message", "role": "developer", "content": [{ "type": "input_text", "text": "Use tools." }] },
                { "role": "user", "content": "Fix it" },
                { "type": "reasoning", "summary": [], "content": [{ "type": "reasoning_text", "text": "Open first." }] },
                { "type": "function_call", "call_id": "c1", "name": "open", "arguments": "{\"file\":\"x\"}" },
                { "type": "custom_tool_call", "call_id": "c2", "name": "patch", "input": "+ a\n+ b" },
                { "type": "function_call_output", "call_id": "c1", "output": "fn main" },
                { "type": "custom_tool_call_output", "call_id": "c2", "output": [{ "type": "input_text", "text": "done" }] }
            ],
            "tools": [
                { "type": "function", "name": "open", "description": "Opens", "parameters": { "type": "object" } },
                { "type": "custom", "name": "patch", "description": "Edits", "format": { "type": "grammar", "definition": "start: line+" } },
                { "type": "namespace", "name": "goals", "tools": [{ "type": "function", "name": "set_goal", "parameters": null }] },
                { "type": "web_search" }
            ]
        });
        let (chat, tools) = into_chat(Format::Responses, request).unwrap();
        let messages = chat["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 5);
        assert_eq!(messages[0]["content"], "Be kind.\n\nUse tools.");
        assert_eq!(messages[2]["reasoning_content"], "Open first.");
        assert_eq!(messages[2]["tool_calls"].as_array().unwrap().len(), 2);
        assert_eq!(messages[2]["tool_calls"][1]["function"]["arguments"], "{\"input\":\"+ a\\n+ b\"}");
        assert_eq!(messages[4], json!({ "role": "tool", "tool_call_id": "c2", "content": "done" }));
        let names: Vec<&str> = chat["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["open", "patch", "set_goal"]);
        assert!(chat["tools"][1]["function"]["description"].as_str().unwrap().contains("start: line+"));
        assert_eq!((&chat["max_tokens"], &chat["reasoning_effort"]), (&json!(70), &json!("low")));
        assert_eq!(tools.group["set_goal"], "goals");
    }

    #[test]
    fn a_text_alone_is_a_request() {
        let (chat, _) = into_chat(Format::Responses, json!({ "input": "Hi" })).unwrap();
        assert_eq!(chat["messages"], json!([{ "role": "user", "content": "Hi" }]));
        assert!(into_chat(Format::Responses, json!({ "messages": [] })).is_err());
        assert!(into_chat(Format::Responses, json!({ "input": "And then?", "previous_response_id": "resp_1" })).is_err());
        assert!(into_chat(Format::Responses, json!({ "input": "Hi", "previous_response_id": null })).is_ok());
        assert!(into_chat(Format::Messages, json!({ "input": "Hi" })).is_err());
        assert!(into_chat(Format::Chat, json!({})).is_err());
    }

    #[test]
    fn messages_events_open_and_close_every_block() {
        let mut reply = Reply::new(Format::Messages, "m".into(), 1, 40, false, Tools::default());
        let events = a_full_reply(&mut reply);
        assert_eq!(kinds(&events), [
            "message_start", "content_block_start", "content_block_delta", "content_block_delta", "content_block_stop", "content_block_start",
            "content_block_delta", "content_block_delta", "content_block_stop", "content_block_start", "content_block_delta", "content_block_delta",
            "content_block_stop", "content_block_start", "content_block_delta", "content_block_stop", "message_delta", "message_stop"
        ]);
        let data = data(&events);
        assert_eq!(data[0]["message"]["usage"]["input_tokens"], 40);
        assert_eq!(data[9]["content_block"], json!({ "type": "tool_use", "id": "a1", "name": "open", "input": {} }));
        assert_eq!(data[9]["index"], 2);
        assert_eq!(data[16]["delta"]["stop_reason"], "tool_use");
        assert_eq!(data[16]["usage"]["output_tokens"], 9);
    }

    #[test]
    fn responses_events_carry_the_whole_reply_at_the_end() {
        let tools = Tools { group: HashMap::from([("open".to_string(), "files".to_string())]), plain_text: vec!["patch".to_string()] };
        let mut reply = Reply::new(Format::Responses, "m".into(), 1, 40, false, tools);
        let events = a_full_reply(&mut reply);
        let data = data(&events);
        assert!(data.iter().enumerate().all(|(n, event)| event["sequence_number"] == n as u64 && event["type"] == events[n].name.clone().unwrap()));
        assert_eq!(events.last().unwrap().name.as_deref(), Some("response.completed"));
        let output = data.last().unwrap()["response"]["output"].as_array().unwrap().clone();
        let done: Vec<Value> = data.iter().filter(|event| event["type"] == "response.output_item.done").map(|event| event["item"].clone()).collect();
        assert_eq!(output, done);
        assert_eq!(output[0]["content"][0]["text"], "Look first.");
        assert_eq!(output[1]["content"][0]["text"], "I read both.");
        assert_eq!((&output[2]["namespace"], &output[2]["arguments"], &output[2]["call_id"]), (&json!("files"), &json!("{\"file\":\"x.rs\"}"), &json!("a1")));
        assert_eq!((&output[3]["type"], &output[3]["input"]), (&json!("custom_tool_call"), &json!("+ line")));
        assert_eq!(data.last().unwrap()["response"]["usage"]["total_tokens"], 49);
    }

    #[test]
    fn the_chat_format_is_what_it_was() {
        let mut reply = Reply::new(Format::Chat, "m".into(), 7, 40, true, Tools::default());
        let mut events = reply.open();
        events.extend(reply.delta(json!({ "content": "Hi" })));
        events.extend(reply.close(Finish::Said, 2));
        assert!(events.iter().all(|event| event.name.is_none()));
        assert_eq!(events.last().unwrap().data, "[DONE]");
        let data = data(&events[..4]);
        assert_eq!(data[0]["choices"][0]["delta"], json!({ "role": "assistant", "content": "" }));
        assert_eq!(data[1]["choices"][0]["delta"], json!({ "content": "Hi" }));
        assert_eq!(data[2]["choices"][0]["finish_reason"], "stop");
        assert_eq!(data[3]["usage"], json!({ "prompt_tokens": 40, "completion_tokens": 2, "total_tokens": 42 }));
    }

    #[test]
    fn a_whole_reply_in_each_format() {
        let message = json!({ "role": "assistant", "content": "Hi", "tool_calls": [{ "id": "c", "type": "function", "function": { "name": "open", "arguments": "{\"n\":1}" } }] });
        let whole = |format| Reply::new(format, "m".into(), 1, 3, false, Tools::default()).whole(message.clone(), Finish::Calls, 2);
        assert_eq!(whole(Format::Chat)["choices"][0]["message"], message);
        let messages = whole(Format::Messages);
        assert_eq!(messages["content"][1], json!({ "type": "tool_use", "id": "c", "name": "open", "input": { "n": 1 } }));
        assert_eq!(messages["stop_reason"], "tool_use");
        let responses = whole(Format::Responses);
        assert_eq!(responses["output"][0]["content"][0]["text"], "Hi");
        assert_eq!(responses["output"][1]["arguments"], "{\"n\":1}");
        assert_eq!(responses["status"], "completed");
    }

    #[test]
    fn a_sign_of_life_adds_nothing_to_the_reply() {
        for format in [Format::Chat, Format::Responses, Format::Messages] {
            let mut reply = Reply::new(format, "m".into(), 1, 3, false, Tools::default());
            reply.open();
            let sign = data(&reply.still_coming());
            assert_eq!(sign.len(), 1);
            assert!(!sign[0].to_string().contains("\"text\""), "{format:?} shows nothing");
            reply.delta(json!({ "content": "Hi" }));
            assert_eq!(reply.parts.len(), usize::from(format != Format::Chat));
        }
    }

    #[test]
    fn a_reply_cut_short_or_failed_says_so() {
        let mut reply = Reply::new(Format::Responses, "m".into(), 1, 3, false, Tools::default());
        reply.delta(json!({ "content": "Once" }));
        assert_eq!(data(&reply.close(Finish::Cut, 1)).last().unwrap()["response"]["incomplete_details"]["reason"], "max_output_tokens");
        let mut reply = Reply::new(Format::Messages, "m".into(), 1, 3, false, Tools::default());
        assert_eq!(data(&reply.fail("no memory"))[0]["error"]["message"], "no memory");
    }
}
