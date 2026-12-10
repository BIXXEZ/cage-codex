use super::{EndpointKind, Utc, Value, bound_prompt_cache_key, json};
use std::collections::BTreeMap;

pub(super) fn chat_completions_to_codex_responses(body: &Value) -> Value {
    let mut instructions = Vec::new();
    let mut input = Vec::new();
    let mut generated_call_seq = 0usize;
    let mut generated_output_seq = 0usize;
    let mut legacy_calls: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for message in body["messages"].as_array().into_iter().flatten() {
        let role = message["role"].as_str().unwrap_or("user");
        let text = chat_content_text(&message["content"]);
        match role {
            "system" | "developer" => {
                if !text.is_empty() {
                    instructions.push(text);
                }
            }
            "tool" => {
                let call_id = message["tool_call_id"].as_str().map(ToString::to_string).unwrap_or_else(|| {
                    generated_output_seq += 1;
                    format!("call_out_{generated_output_seq}")
                });
                input.push(json!({
                    "type": "function_call_output",
                    "call_id": call_id,
                    "output": text
                }));
            }
            "function" => {
                let name = message["name"].as_str().unwrap_or("");
                let call_id = message["tool_call_id"].as_str().map(ToString::to_string).or_else(|| {
                    legacy_calls.get_mut(name).and_then(|ids| if ids.is_empty() { None } else { Some(ids.remove(0)) })
                });
                if let Some(call_id) = call_id {
                    input.push(json!({"type":"function_call_output", "call_id":call_id, "output":text}));
                }
            }
            _ => {
                let parts = chat_content_to_responses_parts(&message["content"], role);
                if !parts.is_empty() {
                    input.push(json!({"type":"message", "role":role, "content":parts}));
                } else if role != "assistant" {
                    input.push(json!({"type":"message", "role":role, "content":[{"type":"input_text","text":""}]}));
                }
                if role == "assistant" {
                    for call in message["tool_calls"].as_array().into_iter().flatten() {
                        let args = match &call["function"]["arguments"] {
                            Value::String(s) => s.clone(),
                            Value::Null => "{}".to_string(),
                            other => other.to_string(),
                        };
                        let call_id = call["id"].as_str().map(ToString::to_string).unwrap_or_else(|| {
                            generated_call_seq += 1;
                            format!("call_tool_{generated_call_seq}")
                        });
                        input.push(json!({"type":"function_call", "call_id":call_id,
                            "name":call["function"]["name"], "arguments":args}));
                    }
                    if let Some(call) = message["function_call"].as_object() {
                        generated_call_seq += 1;
                        let call_id = format!("call_legacy_{generated_call_seq}");
                        let name = call["name"].as_str().unwrap_or("").to_string();
                        if !name.is_empty() {
                            legacy_calls.entry(name.clone()).or_default().push(call_id.clone());
                        }
                        let args = match &call["arguments"] {
                            Value::String(s) => s.clone(),
                            Value::Null => "{}".to_string(),
                            other => other.to_string(),
                        };
                        input.push(json!({"type":"function_call", "call_id":call_id,
                            "name":name, "arguments":args}));
                    }
                }
            }
        }
    }

    let mut out = json!({"model":body["model"].as_str().unwrap_or("gpt-5.3-codex"),
        "instructions":instructions.join("\n\n"), "input":input, "stream":true, "store":false});

    let mut tools = Vec::new();
    if let Some(chat_tools) = body["tools"].as_array() {
        tools.extend(chat_tools.iter().map(|tool| {
            if tool["type"] == "function" {
                if let Some(function) = tool.get("function") {
                    return responses_tool_from_function(function);
                }
            }
            tool.clone()
        }));
    }
    if let Some(legacy) = body["functions"].as_array() {
        tools.extend(legacy.iter().map(responses_tool_from_function));
    }
    if !tools.is_empty() {
        out["tools"] = Value::Array(tools);
    }

    if let Some(choice) = body.get("tool_choice").filter(|x| !x.is_null()) {
        out["tool_choice"] = if choice["type"] == "function" && choice["function"].is_object() {
            json!({"type":"function", "name":choice["function"]["name"]})
        } else {
            choice.clone()
        };
    } else if let Some(choice) = body.get("function_call").filter(|x| !x.is_null()) {
        if choice["name"].is_string() {
            out["tool_choice"] = json!({"type":"function", "name":choice["name"]});
        } else if choice.is_string() {
            out["tool_choice"] = choice.clone();
        }
    }

    let mut reasoning = body.get("reasoning").filter(|x| x.is_object()).cloned();
    if let Some(effort) = body["reasoning_effort"].as_str() {
        if let Some(Value::Object(ref mut obj)) = reasoning {
            obj.entry("effort".to_string()).or_insert_with(|| json!(effort));
        } else {
            reasoning = Some(json!({"effort":effort}));
        }
    }
    if let Some(r) = reasoning {
        out["reasoning"] = r;
    }

    for key in ["max_output_tokens", "max_completion_tokens", "max_tokens"] {
        if let Some(n) = body[key].as_u64() {
            out["max_output_tokens"] = json!(n);
            break;
        }
    }
    if let Some(parallel) = body["parallel_tool_calls"].as_bool() {
        out["parallel_tool_calls"] = json!(parallel);
    }
    if let Some(raw_key) = body.get("prompt_cache_key").and_then(|v| v.as_str()) {
        let bounded = bound_prompt_cache_key(raw_key);
        if !bounded.is_empty() {
            out["prompt_cache_key"] = json!(bounded);
        }
    }
    if let Some(v) = body.get("prompt_cache_retention").filter(|x| !x.is_null()) {
        out["prompt_cache_retention"] = v.clone();
    }
    out
}

fn chat_content_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str().or_else(|| p["content"].as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn chat_content_to_responses_parts(content: &Value, role: &str) -> Vec<Value> {
    let text_kind = if role == "assistant" {
        "output_text"
    } else {
        "input_text"
    };
    match content {
        Value::String(text) => {
            if role == "assistant" && text.is_empty() {
                Vec::new()
            } else {
                vec![json!({"type": text_kind, "text": text})]
            }
        }
        Value::Array(parts) => {
            let mut out = Vec::with_capacity(parts.len());
            for part in parts {
                let ptype = part["type"].as_str().unwrap_or("");
                match ptype {
                    "image_url" => {
                        let url = part["image_url"]["url"]
                            .as_str()
                            .or_else(|| part["image_url"].as_str());
                        if let Some(url) = url.filter(|u| !u.is_empty()) {
                            let mut img = json!({
                                "type": "input_image",
                                "image_url": url
                            });
                            if let Some(detail) = part["image_url"]["detail"]
                                .as_str()
                                .or_else(|| part["detail"].as_str())
                                .filter(|d| !d.is_empty())
                            {
                                img["detail"] = json!(detail);
                            }
                            out.push(img);
                        }
                    }
                    "input_image" => {
                        let mut img = json!({"type": "input_image"});
                        if let Some(url) = part["image_url"]
                            .as_str()
                            .or_else(|| part["image_url"]["url"].as_str())
                            .filter(|u| !u.is_empty())
                        {
                            img["image_url"] = json!(url);
                        }
                        if let Some(fid) = part["file_id"].as_str().filter(|f| !f.is_empty()) {
                            img["file_id"] = json!(fid);
                        }
                        if let Some(detail) = part["detail"].as_str().filter(|d| !d.is_empty()) {
                            img["detail"] = json!(detail);
                        }
                        if img.get("image_url").is_some() || img.get("file_id").is_some() {
                            out.push(img);
                        }
                    }
                    "input_file" => {
                        out.push(part.clone());
                    }
                    _ => {
                        if let Some(txt) = part["text"]
                            .as_str()
                            .or_else(|| part["content"].as_str())
                        {
                            if role != "assistant" || !txt.is_empty() {
                                out.push(json!({"type": text_kind, "text": txt}));
                            }
                        }
                    }
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

fn responses_tool_from_function(function: &Value) -> Value {
    if let Some(mut obj) = function.as_object().cloned() {
        obj.insert("type".into(), json!("function"));
        Value::Object(obj)
    } else {
        function.clone()
    }
}

// Keep bytes until a complete frame arrives: HTTP chunks can bisect UTF-8 or CRLF.
#[derive(Default)]
pub(super) struct SseFrames {
    line: Vec<u8>,
    frame: Vec<u8>,
}
impl SseFrames {
    pub(super) fn push(&mut self, bytes: &[u8], mut emit: impl FnMut(&str)) {
        for piece in bytes.split_inclusive(|b| *b == b'\n') {
            self.line.extend_from_slice(piece);
            if piece.ends_with(b"\n") {
                if self.line == b"\n" || self.line == b"\r\n" {
                    emit(&String::from_utf8_lossy(&self.frame));
                    self.frame.clear();
                } else {
                    self.frame.extend_from_slice(&self.line);
                }
                self.line.clear();
            }
        }
    }
    pub(super) fn finish(self, mut emit: impl FnMut(&str)) {
        let mut frame = self.frame;
        frame.extend_from_slice(&self.line);
        if !frame.is_empty() {
            emit(&String::from_utf8_lossy(&frame));
        }
    }
}

pub(super) fn sse_json(frame: &str) -> Option<Value> {
    let data = frame
        .lines()
        .filter_map(|l| l.strip_prefix("data:"))
        .map(|s| s.strip_prefix(' ').unwrap_or(s))
        .collect::<Vec<_>>()
        .join("\n");
    serde_json::from_str(&data).ok()
}

fn outputs(response: &Value) -> impl Iterator<Item = &Value> {
    response["output"].as_array().into_iter().flatten()
}

fn function_call(item: &Value) -> Option<Value> {
    if item["type"] != "function_call" {
        return None;
    }
    let id = item["call_id"].as_str().or_else(|| item["id"].as_str())?;
    Some(json!({"id":id, "type":"function",
        "function":{"name":item["name"].as_str()?, "arguments":item["arguments"].as_str().unwrap_or("")}}))
}

fn message_part_text(item: &Value, kind: &str, field: &str) -> String {
    item["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["type"] == kind)
        .filter_map(|part| part[field].as_str())
        .collect()
}

fn reasoning_item_text(item: &Value) -> String {
    let summary = item["summary"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["type"] == "summary_text" || part["type"] == "text")
        .filter_map(|part| part["text"].as_str())
        .collect::<String>();
    if !summary.is_empty() {
        return summary;
    }
    let content = item["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["type"] == "reasoning_text" || part["type"] == "text")
        .filter_map(|part| part["text"].as_str())
        .collect::<String>();
    if !content.is_empty() {
        return content;
    }
    item["text"].as_str().unwrap_or("").to_string()
}

fn finish_reason(response: &Value, has_calls: bool) -> &'static str {
    match response["incomplete_details"]["reason"].as_str() {
        Some("max_output_tokens") => "length",
        Some("content_filter") => "content_filter",
        _ if has_calls => "tool_calls",
        _ => "stop",
    }
}

fn chat_usage(resp: &Value) -> Value {
    let prompt = resp["usage"]["input_tokens"].as_i64().unwrap_or(0);
    let completion = resp["usage"]["output_tokens"].as_i64().unwrap_or(0);
    let mut usage = json!({"prompt_tokens":prompt,"completion_tokens":completion,
        "total_tokens":resp["usage"]["total_tokens"].as_i64().unwrap_or_else(|| prompt.saturating_add(completion))});
    for (source, dest) in [
        ("input_tokens_details", "prompt_tokens_details"),
        ("output_tokens_details", "completion_tokens_details"),
    ] {
        if let Some(details) = resp["usage"].get(source) {
            usage[dest] = details.clone();
        }
    }
    if let Some(cached) = resp["usage"]["input_tokens_details"]["cached_tokens"]
        .as_i64()
        .or_else(|| resp["usage"]["prompt_tokens_details"]["cached_tokens"].as_i64())
        .or_else(|| resp["usage"]["cached_tokens"].as_i64())
    {
        if !usage["prompt_tokens_details"].is_object() {
            usage["prompt_tokens_details"] = json!({});
        }
        usage["prompt_tokens_details"]["cached_tokens"] = json!(cached);
    }
    usage
}

pub(super) fn responses_json_to_chat_json(resp: &Value, model: &str, trace: &str) -> Value {
    let text = outputs(resp)
        .filter(|item| item["type"] == "message")
        .map(|item| message_part_text(item, "output_text", "text"))
        .collect::<String>();
    let refusal = outputs(resp)
        .filter(|item| item["type"] == "message")
        .map(|item| message_part_text(item, "refusal", "refusal"))
        .collect::<String>();
    let reasoning = outputs(resp)
        .filter(|item| item["type"] == "reasoning")
        .map(reasoning_item_text)
        .collect::<String>();
    let calls: Vec<_> = outputs(resp).filter_map(function_call).collect();
    let finish = finish_reason(resp, !calls.is_empty());
    let mut message = json!({"role":"assistant","content":text});
    if !calls.is_empty() {
        if text.is_empty() {
            message["content"] = Value::Null;
        }
        message["tool_calls"] = json!(calls);
    }
    if !refusal.is_empty() {
        message["refusal"] = json!(refusal);
    }
    if !reasoning.is_empty() {
        message["reasoning_content"] = json!(reasoning);
    }
    json!({"id":resp["id"].as_str().unwrap_or(trace), "object":"chat.completion",
        "created":resp["created_at"].as_i64().unwrap_or_else(|| Utc::now().timestamp()),
        "model":resp["model"].as_str().unwrap_or(model), "choices":[{"index":0,"message":message,
        "finish_reason":finish}], "usage":chat_usage(resp)})
}

pub(super) struct ChatStream<'a> {
    model: &'a str,
    trace: &'a str,
    created: i64,
    role_sent: bool,
    pub(super) ended: bool,
    pub(super) failed: bool,
    include_usage: bool,
    // Responses output indices include non-tool items; Chat indices count tools only.
    tools: BTreeMap<u64, (usize, String)>,
    text_sent: BTreeMap<u64, String>,
    refusal_sent: BTreeMap<u64, String>,
    reasoning_sent: BTreeMap<u64, String>,
}

impl<'a> ChatStream<'a> {
    pub(super) fn new(model: &'a str, trace: &'a str, include_usage: bool) -> Self {
        Self {
            model,
            trace,
            created: Utc::now().timestamp(),
            role_sent: false,
            ended: false,
            failed: false,
            include_usage,
            tools: BTreeMap::new(),
            text_sent: BTreeMap::new(),
            refusal_sent: BTreeMap::new(),
            reasoning_sent: BTreeMap::new(),
        }
    }

    fn chunk(&self, choices: Value, usage: Option<Value>) -> String {
        let mut value = json!({"id":self.trace,"object":"chat.completion.chunk","created":self.created,
            "model":self.model,"choices":choices});
        if self.include_usage {
            value["usage"] = usage.unwrap_or(Value::Null);
        }
        format!("data: {value}\n\n")
    }

    fn start_tool(&mut self, idx: u64, item: &Value) -> Option<Value> {
        if self.tools.contains_key(&idx) {
            return None;
        }
        let mut call = function_call(item)?;
        let index = self.tools.len();
        self.tools.insert(
            idx,
            (index, call["function"]["arguments"].as_str().unwrap_or("").to_owned()),
        );
        call["index"] = json!(index);
        Some(json!({"tool_calls":[call]}))
    }

    fn append_args(&mut self, idx: u64, text: &str, full: bool) -> Option<Value> {
        let (index, sent) = self.tools.get_mut(&idx)?;
        let delta = if full { text.strip_prefix(sent.as_str())? } else { text };
        if delta.is_empty() {
            return None;
        }
        sent.push_str(delta);
        Some(json!({"tool_calls":[{"index":index,"function":{"arguments":delta}}]}))
    }

    fn append_stream_text(
        sent_map: &mut BTreeMap<u64, String>,
        idx: u64,
        text: &str,
        full: bool,
    ) -> Option<String> {
        let sent = sent_map.entry(idx).or_default();
        let delta = if full {
            text.strip_prefix(sent.as_str())?.to_string()
        } else {
            text.to_string()
        };
        if delta.is_empty() {
            return None;
        }
        sent.push_str(&delta);
        Some(delta)
    }

    fn emit_text_like(&mut self, idx: u64, text: &str, full: bool, kind: &str) -> Option<Value> {
        let map = match kind {
            "content" => &mut self.text_sent,
            "refusal" => &mut self.refusal_sent,
            _ => &mut self.reasoning_sent,
        };
        Self::append_stream_text(map, idx, text, full).map(|delta| {
            if kind == "content" {
                json!({"content":delta})
            } else if kind == "refusal" {
                json!({"refusal":delta})
            } else {
                json!({"reasoning_content":delta})
            }
        })
    }

    pub(super) fn frame(&mut self, frame: &str) -> Vec<String> {
        let Some(event) = sse_json(frame) else {
            return Vec::new();
        };
        if self.ended {
            return Vec::new();
        }
        let index = event["output_index"].as_u64().unwrap_or(0);
        let mut deltas = Vec::new();
        let mut terminal = None;
        let event_type = event["type"].as_str().unwrap_or("");
        match event_type {
            "response.output_text.delta" => {
                if let Some(delta) = event["delta"].as_str() {
                    if let Some(d) = self.emit_text_like(index, delta, false, "content") {
                        deltas.push(d);
                    }
                }
            }
            "response.output_text.done" => {
                if let Some(text) = event["text"].as_str().or_else(|| event["delta"].as_str()) {
                    if let Some(d) = self.emit_text_like(index, text, true, "content") {
                        deltas.push(d);
                    }
                }
            }
            "response.refusal.delta" => {
                if let Some(delta) = event["delta"].as_str() {
                    if let Some(d) = self.emit_text_like(index, delta, false, "refusal") {
                        deltas.push(d);
                    }
                }
            }
            "response.refusal.done" => {
                if let Some(text) = event["refusal"].as_str().or_else(|| event["text"].as_str()) {
                    if let Some(d) = self.emit_text_like(index, text, true, "refusal") {
                        deltas.push(d);
                    }
                }
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                if let Some(delta) = event["delta"].as_str() {
                    if let Some(d) = self.emit_text_like(index, delta, false, "reasoning") {
                        deltas.push(d);
                    }
                }
            }
            "response.reasoning_summary_text.done" | "response.reasoning_text.done" => {
                if let Some(text) = event["text"].as_str().or_else(|| event["delta"].as_str()) {
                    if let Some(d) = self.emit_text_like(index, text, true, "reasoning") {
                        deltas.push(d);
                    }
                }
            }
            "response.output_item.added" | "response.output_item.done" => {
                let item = &event["item"];
                if item["type"] == "function_call" {
                    if let Some(delta) = self.start_tool(index, item) {
                        deltas.push(delta);
                    } else if let Some(args) = item["arguments"].as_str() {
                        if let Some(delta) = self.append_args(index, args, true) {
                            deltas.push(delta);
                        }
                    }
                } else if item["type"] == "message" {
                    let text = message_part_text(item, "output_text", "text");
                    if let Some(d) = self.emit_text_like(index, &text, true, "content") {
                        deltas.push(d);
                    }
                    let refusal = message_part_text(item, "refusal", "refusal");
                    if let Some(d) = self.emit_text_like(index, &refusal, true, "refusal") {
                        deltas.push(d);
                    }
                } else if item["type"] == "reasoning" {
                    let text = reasoning_item_text(item);
                    if let Some(d) = self.emit_text_like(index, &text, true, "reasoning") {
                        deltas.push(d);
                    }
                }
            }
            "response.function_call_arguments.delta" | "response.function_call_arguments.done" => {
                let full = event_type == "response.function_call_arguments.done";
                if let Some(args) = event[if full { "arguments" } else { "delta" }].as_str() {
                    if let Some(delta) = self.append_args(index, args, full) {
                        deltas.push(delta);
                    }
                }
            }
            "response.completed" | "response.done" | "response.incomplete" => {
                let response = &event["response"];
                for (idx, item) in outputs(response).enumerate() {
                    let idx = idx as u64;
                    if item["type"] == "function_call" {
                        if let Some(delta) = self.start_tool(idx, item) {
                            deltas.push(delta);
                        } else if let Some(args) = item["arguments"].as_str() {
                            if let Some(delta) = self.append_args(idx, args, true) {
                                deltas.push(delta);
                            }
                        }
                    } else if item["type"] == "message" {
                        let text = message_part_text(item, "output_text", "text");
                        if let Some(d) = self.emit_text_like(idx, &text, true, "content") {
                            deltas.push(d);
                        }
                        let refusal = message_part_text(item, "refusal", "refusal");
                        if let Some(d) = self.emit_text_like(idx, &refusal, true, "refusal") {
                            deltas.push(d);
                        }
                    } else if item["type"] == "reasoning" {
                        let text = reasoning_item_text(item);
                        if let Some(d) = self.emit_text_like(idx, &text, true, "reasoning") {
                            deltas.push(d);
                        }
                    }
                }
                self.ended = true;
                terminal = Some(response);
            }
            "response.failed" | "error" => {
                self.ended = true;
                self.failed = true;
                return vec![Self::error_frame("Upstream Responses stream failed")];
            }
            _ => {}
        }
        let mut chunks = Vec::new();
        if !self.role_sent && (!deltas.is_empty() || terminal.is_some()) {
            self.role_sent = true;
            deltas.insert(0, json!({"role":"assistant"}));
        }
        for delta in deltas {
            chunks.push(self.chunk(json!([{"index":0,"delta":delta,"finish_reason":null}]), None));
        }
        if let Some(response) = terminal {
            chunks.push(self.chunk(
                json!([{"index":0,"delta":{},"finish_reason":finish_reason(response, !self.tools.is_empty())}]),
                None,
            ));
            if self.include_usage {
                chunks.push(self.chunk(json!([]), Some(chat_usage(response))));
            }
        }
        chunks
    }

    pub(super) fn error_frame(message: &str) -> String {
        format!("data: {}\n\n", json!({"error":{"type":"cage_gateway_error","message":message}}))
    }
}

pub(super) fn assemble_sse_into_json(raw: &str, kind: EndpointKind, model: &str, trace: &str) -> Option<Value> {
    let mut events = Vec::new();
    let mut frames = SseFrames::default();
    frames.push(raw.as_bytes(), |frame| events.extend(sse_json(frame)));
    frames.finish(|frame| events.extend(sse_json(frame)));
    // Preserve full terminal output and supplement absent items with item snapshots/deltas.
    let mut items: BTreeMap<u64, Value> = BTreeMap::new();
    let mut text: BTreeMap<u64, String> = BTreeMap::new();
    let mut reasoning: BTreeMap<u64, String> = BTreeMap::new();
    let mut terminal = None;
    for event in events {
        let idx = event["output_index"].as_u64().unwrap_or(0);
        let event_type = event["type"].as_str().unwrap_or("");
        match event_type {
            "response.output_item.added" | "response.output_item.done" => {
                items.insert(idx, event["item"].clone());
            }
            "response.function_call_arguments.delta" | "response.function_call_arguments.done" => {
                if let Some(item) = items.get_mut(&idx) {
                    if let Some(args) = event["arguments"].as_str() {
                        item["arguments"] = json!(args);
                    } else if let Some(delta) = event["delta"].as_str() {
                        item["arguments"] = json!(format!("{}{delta}", item["arguments"].as_str().unwrap_or("")));
                    }
                }
            }
            "response.output_text.delta" => {
                text.entry(idx).or_default().push_str(event["delta"].as_str().unwrap_or(""));
            }
            "response.output_text.done" => {
                if let Some(done) = event["text"].as_str() {
                    let entry = text.entry(idx).or_default();
                    if entry.is_empty() || done.starts_with(entry.as_str()) {
                        *entry = done.to_string();
                    }
                }
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                reasoning.entry(idx).or_default().push_str(event["delta"].as_str().unwrap_or(""));
            }
            "response.reasoning_summary_text.done" | "response.reasoning_text.done" => {
                if let Some(done) = event["text"].as_str() {
                    let entry = reasoning.entry(idx).or_default();
                    if entry.is_empty() || done.starts_with(entry.as_str()) {
                        *entry = done.to_string();
                    }
                }
            }
            "response.completed" | "response.done" | "response.incomplete" if event["response"].is_object() => {
                terminal = Some(event["response"].clone());
                break;
            }
            "response.failed" | "error" => return None,
            _ => {}
        }
    }
    let mut response = terminal?;
    for (idx, item) in outputs(&response).enumerate() {
        items.insert(idx as u64, item.clone());
    }

    let mut output: Vec<_> = items.into_values().collect();
    let has_text = output.iter().any(|item| {
        item["type"] == "message" && !message_part_text(item, "output_text", "text").is_empty()
    });
    if !has_text {
        for value in text.into_values().filter(|s| !s.is_empty()) {
            output.push(json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":value}]}));
        }
    }
    let has_reasoning = output.iter().any(|item| {
        item["type"] == "reasoning" && !reasoning_item_text(item).is_empty()
    });
    if !has_reasoning {
        for value in reasoning.into_values().filter(|s| !s.is_empty()) {
            output.push(json!({"type":"reasoning","summary":[{"type":"summary_text","text":value}]}));
        }
    }
    response["output"] = json!(output);
    Some(if kind == EndpointKind::ChatCompletions {
        responses_json_to_chat_json(&response, model, trace)
    } else {
        response
    })
}

#[cfg(test)]
#[path = "gateway_chat_tests.rs"]
mod tests;
