use super::*;

#[test]
fn chat_to_responses_translates_tools_tool_choice_history_and_reasoning() {
    let req = json!({
        "model": "gpt-6.2-sol",
        "reasoning_effort": "high",
        "parallel_tool_calls": false,
        "tool_choice": {
            "type": "function",
            "function": { "name": "ping" }
        },
        "tools": [
            {
                "type": "function",
                "function": {
                    "name": "ping",
                    "description": "Ping tool",
                    "parameters": {
                        "type": "object",
                        "properties": { "x": { "type": "integer" } },
                        "required": ["x"]
                    },
                    "strict": true
                }
            }
        ],
        "messages": [
            { "role": "system", "content": "Be strict." },
            { "role": "developer", "content": "Always use tools." },
            { "role": "user", "content": [{ "type": "text", "text": "Run ping" }] },
            {
                "role": "assistant",
                "content": null,
                "tool_calls": [
                    {
                        "id": "call_1",
                        "type": "function",
                        "function": { "name": "ping", "arguments": "{\"x\":1}" }
                    }
                ]
            },
            { "role": "tool", "tool_call_id": "call_1", "content": "{\"ok\":true}" }
        ]
    });

    let out = chat_completions_to_codex_responses(&req);
    assert_eq!(out["model"], "gpt-6.2-sol");
    assert_eq!(out["instructions"], "Be strict.\n\nAlways use tools.");
    assert_eq!(out["stream"], true);
    assert_eq!(out["store"], false);
    assert_eq!(out["reasoning"], json!({ "effort": "high" }));
    assert_eq!(out["parallel_tool_calls"], false);
    assert_eq!(out["tool_choice"], json!({ "type": "function", "name": "ping" }));
    assert_eq!(
        out["tools"],
        json!([{
            "type": "function",
            "name": "ping",
            "description": "Ping tool",
            "parameters": {
                "type": "object",
                "properties": { "x": { "type": "integer" } },
                "required": ["x"]
            },
            "strict": true
        }])
    );

    let input = out["input"].as_array().unwrap();
    assert_eq!(input.len(), 3);
    assert_eq!(
        input[0],
        json!({ "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "Run ping" }] })
    );
    assert_eq!(
        input[1],
        json!({ "type": "function_call", "call_id": "call_1", "name": "ping", "arguments": "{\"x\":1}" })
    );
    assert_eq!(
        input[2],
        json!({ "type": "function_call_output", "call_id": "call_1", "output": "{\"ok\":true}" })
    );
}

#[test]
fn responses_json_to_chat_json_translates_tool_calls_and_usage() {
    let resp = json!({
        "id": "resp_tools_1",
        "created_at": 1795890000,
        "model": "gpt-6.2-sol",
        "status": "completed",
        "output": [
            {
                "type": "function_call",
                "call_id": "call_abc",
                "name": "ping",
                "arguments": "{\"x\":42}"
            }
        ],
        "usage": {
            "input_tokens": 50,
            "output_tokens": 12,
            "total_tokens": 62,
            "input_tokens_details": { "cached_tokens": 10 },
            "output_tokens_details": { "reasoning_tokens": 4 }
        }
    });

    let chat = responses_json_to_chat_json(&resp, "gpt-6.2-sol", "tr_1");
    assert_eq!(chat["id"], "resp_tools_1");
    assert_eq!(chat["object"], "chat.completion");
    assert_eq!(chat["choices"][0]["finish_reason"], "tool_calls");
    assert!(chat["choices"][0]["message"]["content"].is_null());
    assert_eq!(
        chat["choices"][0]["message"]["tool_calls"],
        json!([{
            "id": "call_abc",
            "type": "function",
            "function": { "name": "ping", "arguments": "{\"x\":42}" }
        }])
    );
    assert_eq!(chat["usage"]["prompt_tokens"], 50);
    assert_eq!(chat["usage"]["completion_tokens"], 12);
    assert_eq!(chat["usage"]["prompt_tokens_details"]["cached_tokens"], 10);
    assert_eq!(chat["usage"]["completion_tokens_details"]["reasoning_tokens"], 4);
}

#[test]
fn sse_chat_stream_translates_chunked_tool_calls_and_usage_without_duplication() {
    let sse = concat!(
        "event: response.output_item.added\r\n",
        "data: {\"type\":\"response.output_item.added\",\"output_index\":0,\"item\":{\"type\":\"message\"}}\r\n\r\n",
        "event: response.output_text.delta\r\n",
        "data: {\"type\":\"response.output_text.delta\",\"output_index\":0,\"delta\":\"Let me check.\"}\r\n\r\n",
        "event: response.output_item.added\r\n",
        "data: {\"type\":\"response.output_item.added\",\"output_index\":1,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_77\",\"name\":\"ping\",\"arguments\":\"\"}}\r\n\r\n",
        "event: response.function_call_arguments.delta\r\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":1,\"delta\":\"{\\\"x\\\":\"}\r\n\r\n",
        "event: response.function_call_arguments.delta\r\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":1,\"delta\":\"9}\"}\r\n\r\n",
        "event: response.function_call_arguments.done\r\n",
        "data: {\"type\":\"response.function_call_arguments.done\",\"output_index\":1,\"arguments\":\"{\\\"x\\\":9}\"}\r\n\r\n",
        "event: response.completed\r\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_s1\",\"output\":[{\"type\":\"message\",\"content\":[{\"type\":\"output_text\",\"text\":\"Let me check.\"}]},{\"type\":\"function_call\",\"call_id\":\"call_77\",\"name\":\"ping\",\"arguments\":\"{\\\"x\\\":9}\"}],\"usage\":{\"input_tokens\":30,\"output_tokens\":10}}}\r\n\r\n"
    );

    let mut frames = SseFrames::default();
    let mut chat = ChatStream::new("gpt-6.2-sol", "tr_stream", true);
    let mut emitted = Vec::new();
    // Feed in awkward 17-byte chunks to verify CRLF and frame boundary buffering.
    for chunk in sse.as_bytes().chunks(17) {
        frames.push(chunk, |frame| {
            emitted.extend(chat.frame(frame));
        });
    }
    frames.finish(|frame| {
        emitted.extend(chat.frame(frame));
    });

    assert!(chat.ended);
    assert!(!chat.failed);

    let parsed: Vec<Value> = emitted
        .iter()
        .filter_map(|s| sse_json(s))
        .collect();

    assert_eq!(parsed[0]["choices"][0]["delta"]["role"], "assistant");
    assert_eq!(parsed[1]["choices"][0]["delta"]["content"], "Let me check.");
    assert_eq!(parsed[2]["choices"][0]["delta"]["tool_calls"][0]["index"], 0);
    assert_eq!(parsed[2]["choices"][0]["delta"]["tool_calls"][0]["id"], "call_77");
    assert_eq!(parsed[2]["choices"][0]["delta"]["tool_calls"][0]["function"]["name"], "ping");

    let mut args_reassembled = String::new();
    for p in &parsed {
        if let Some(arr) = p["choices"][0]["delta"]["tool_calls"].as_array() {
            if let Some(part) = arr[0]["function"]["arguments"].as_str() {
                args_reassembled.push_str(part);
            }
        }
    }
    assert_eq!(args_reassembled, "{\"x\":9}");

    let finish_chunk = parsed
        .iter()
        .find(|p| p["choices"].as_array().is_some_and(|c| !c.is_empty() && !c[0]["finish_reason"].is_null()))
        .expect("finish_reason chunk");
    assert_eq!(finish_chunk["choices"][0]["finish_reason"], "tool_calls");

    let usage_chunk = parsed.last().expect("usage chunk");
    assert_eq!(usage_chunk["choices"], json!([]));
    assert_eq!(usage_chunk["usage"]["total_tokens"], 40);
}

#[test]
fn assemble_sse_into_json_handles_tool_calls_and_errors() {
    let sse_ok = concat!(
        "data: {\"type\":\"response.output_item.added\",\"output_index\":0,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_99\",\"name\":\"lookup\",\"arguments\":\"\"}}\n\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":0,\"delta\":\"{\\\"q\\\":\\\"ok\\\"}\"}\n\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_a1\",\"usage\":{\"input_tokens\":12,\"output_tokens\":5}}}\n\n"
    );

    let assembled = assemble_sse_into_json(sse_ok, EndpointKind::ChatCompletions, "gpt-6.2-sol", "tr_a1")
        .expect("assembled json");
    assert_eq!(assembled["choices"][0]["finish_reason"], "tool_calls");
    assert_eq!(assembled["choices"][0]["message"]["tool_calls"][0]["id"], "call_99");
    assert_eq!(
        assembled["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"],
        "{\"q\":\"ok\"}"
    );

    let sse_err = "data: {\"type\":\"response.failed\",\"response\":{\"id\":\"resp_err\"}}\n\n";
    assert!(assemble_sse_into_json(sse_err, EndpointKind::ChatCompletions, "gpt-6.2-sol", "tr_e1").is_none());
}

#[test]
fn chat_to_responses_translates_reasoning_object_limits_and_legacy_functions() {
    let req = json!({
        "model": "gpt-6.2-sol",
        "reasoning": { "effort": "low", "summary": "concise" },
        "max_completion_tokens": 33,
        "functions": [{
            "name": "legacy_ping",
            "description": "Legacy ping",
            "parameters": { "type": "object", "properties": { "x": { "type": "integer" } } }
        }],
        "function_call": { "name": "legacy_ping" },
        "messages": [
            {
                "role": "assistant",
                "content": null,
                "function_call": { "name": "legacy_ping", "arguments": "{\"x\":1}" }
            },
            { "role": "function", "name": "legacy_ping", "content": "{\"ok\":true}" },
            { "role": "user", "content": "again" }
        ]
    });

    let out = chat_completions_to_codex_responses(&req);
    assert_eq!(out["reasoning"], json!({ "effort": "low", "summary": "concise" }));
    assert_eq!(out["max_output_tokens"], 33);
    assert_eq!(out["tool_choice"], json!({ "type": "function", "name": "legacy_ping" }));
    assert_eq!(out["tools"][0]["type"], "function");
    assert_eq!(out["tools"][0]["name"], "legacy_ping");

    let input = out["input"].as_array().unwrap();
    assert_eq!(input.len(), 3);
    assert_eq!(input[0]["type"], "function_call");
    assert_eq!(input[0]["call_id"], "call_legacy_1");
    assert_eq!(input[0]["name"], "legacy_ping");
    assert_eq!(input[1]["type"], "function_call_output");
    assert_eq!(input[1]["call_id"], input[0]["call_id"]);
    assert_eq!(input[1]["output"], "{\"ok\":true}");
    assert_eq!(input[2]["type"], "message");
}

#[test]
fn responses_json_to_chat_json_translates_parallel_calls_reasoning_and_length() {
    let resp = json!({
        "id": "resp_parallel",
        "created_at": 1795890001,
        "model": "gpt-6.2-sol",
        "incomplete_details": { "reason": "max_output_tokens" },
        "output": [
            {
                "type": "reasoning",
                "summary": [{ "type": "summary_text", "text": "Need two lookups." }]
            },
            { "type": "function_call", "call_id": "call_a", "name": "lookup", "arguments": "{\"q\":\"a\"}" },
            { "type": "function_call", "call_id": "call_b", "name": "lookup", "arguments": "{\"q\":\"b\"}" }
        ],
        "usage": { "input_tokens": 20, "output_tokens": 9, "total_tokens": 29 }
    });

    let chat = responses_json_to_chat_json(&resp, "gpt-6.2-sol", "tr_parallel");
    assert_eq!(chat["choices"][0]["finish_reason"], "length");
    assert_eq!(chat["choices"][0]["message"]["reasoning_content"], "Need two lookups.");
    let calls = chat["choices"][0]["message"]["tool_calls"].as_array().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["id"], "call_a");
    assert_eq!(calls[1]["id"], "call_b");
    assert_eq!(calls[1]["function"]["arguments"], "{\"q\":\"b\"}");
}

#[test]
fn sse_chat_stream_translates_parallel_interleaved_tool_arguments() {
    let sse = concat!(
        "data: {\"type\":\"response.output_item.added\",\"output_index\":1,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_a\",\"name\":\"lookup\",\"arguments\":\"\"}}\n\n",
        "data: {\"type\":\"response.output_item.added\",\"output_index\":3,\"item\":{\"type\":\"function_call\",\"call_id\":\"call_b\",\"name\":\"lookup\",\"arguments\":\"\"}}\n\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":1,\"delta\":\"{\\\"q\\\":\\\"a\"}\n\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":3,\"delta\":\"{\\\"q\\\":\\\"b\"}\n\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":1,\"delta\":\"\\\"}\"}\n\n",
        "data: {\"type\":\"response.function_call_arguments.delta\",\"output_index\":3,\"delta\":\"\\\"}\"}\n\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_par_sse\",\"output\":[{\"type\":\"function_call\",\"call_id\":\"call_a\",\"name\":\"lookup\",\"arguments\":\"{\\\"q\\\":\\\"a\\\"}\"},{\"type\":\"function_call\",\"call_id\":\"call_b\",\"name\":\"lookup\",\"arguments\":\"{\\\"q\\\":\\\"b\\\"}\"}],\"usage\":{\"input_tokens\":10,\"output_tokens\":5}}}\n\n"
    );

    let mut frames = SseFrames::default();
    let mut chat = ChatStream::new("gpt-6.2-sol", "tr_par", true);
    let mut emitted = Vec::new();
    for chunk in sse.as_bytes().chunks(11) {
        frames.push(chunk, |frame| emitted.extend(chat.frame(frame)));
    }
    frames.finish(|frame| emitted.extend(chat.frame(frame)));
    assert!(chat.ended);
    let parsed: Vec<Value> = emitted.iter().filter_map(|s| sse_json(s)).collect();

    let mut by_index: BTreeMap<u64, String> = BTreeMap::new();
    let mut ids: BTreeMap<u64, String> = BTreeMap::new();
    for p in &parsed {
        if let Some(arr) = p["choices"][0]["delta"]["tool_calls"].as_array() {
            for call in arr {
                let idx = call["index"].as_u64().unwrap();
                if let Some(id) = call["id"].as_str() { ids.insert(idx, id.to_string()); }
                if let Some(part) = call["function"]["arguments"].as_str() {
                    by_index.entry(idx).or_default().push_str(part);
                }
            }
        }
    }
    assert_eq!(ids[&0], "call_a");
    assert_eq!(ids[&1], "call_b");
    assert_eq!(by_index[&0], "{\"q\":\"a\"}");
    assert_eq!(by_index[&1], "{\"q\":\"b\"}");
    assert!(parsed.iter().any(|p| p["choices"][0]["finish_reason"] == "tool_calls"));
}

#[test]
fn sse_chat_stream_uses_done_fallbacks_and_reasoning_deltas() {
    let sse = concat!(
        "data: {\"type\":\"response.reasoning_summary_text.delta\",\"output_index\":0,\"delta\":\"Check first.\"}\n\n",
        "data: {\"type\":\"response.output_text.done\",\"output_index\":1,\"text\":\"Done fallback\"}\n\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_done_fallback\",\"output\":[{\"type\":\"message\",\"content\":[{\"type\":\"output_text\",\"text\":\"Done fallback\"}]}],\"usage\":{\"input_tokens\":4,\"output_tokens\":3}}}\n\n"
    );
    let mut frames = SseFrames::default();
    let mut chat = ChatStream::new("gpt-6.2-sol", "tr_done", true);
    let mut emitted = Vec::new();
    frames.push(sse.as_bytes(), |frame| emitted.extend(chat.frame(frame)));
    frames.finish(|frame| emitted.extend(chat.frame(frame)));
    let parsed: Vec<Value> = emitted.iter().filter_map(|s| sse_json(s)).collect();
    assert!(parsed.iter().any(|p| p["choices"][0]["delta"]["reasoning_content"] == "Check first."));
    assert!(parsed.iter().any(|p| p["choices"][0]["delta"]["content"] == "Done fallback"));
}

#[test]
fn assemble_sse_into_json_uses_output_text_done_when_deltas_are_absent() {
    let sse = concat!(
        "data: {\"type\":\"response.output_text.done\",\"output_index\":0,\"text\":\"complete text\"}\n\n",
        "data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_text_done\",\"usage\":{\"input_tokens\":2,\"output_tokens\":2}}}\n\n"
    );
    let assembled = assemble_sse_into_json(sse, EndpointKind::ChatCompletions, "gpt-6.2-sol", "tr_text_done")
        .expect("assembled json");
    assert_eq!(assembled["choices"][0]["message"]["content"], "complete text");
}
