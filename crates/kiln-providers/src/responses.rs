//! The Responses API (`/responses`): the request body built from a
//! `ChatRequest`, and its stream events turned into the same `StreamEvent`s and
//! `Completion` as Chat Completions.
//!
//! Requests use `store: false` so the provider keeps nothing. Reasoning models
//! return their reasoning as encrypted items (`include:
//! ["reasoning.encrypted_content"]`); the agent sends those back with the next
//! step, which is what lets a model reason and call tools in one turn.

use serde_json::{Map, Value, json};

use crate::stream::{Accumulator, error_from_body, parse_usage};
use crate::{
    ChatRequest, Content, FunctionCall, Message, Part, ProviderError, Role, StreamEvent, ToolCall,
    ToolChoice,
};

/// Request options the client may turn off when a provider rejects them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Opts {
    pub include_reasoning: bool,
    pub store_false: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            include_reasoning: true,
            store_false: true,
        }
    }
}

fn text_of(c: &Option<Content>) -> String {
    match c {
        None => String::new(),
        Some(Content::Text(t)) => t.clone(),
        Some(Content::Parts(parts)) => parts
            .iter()
            .filter_map(|p| match p {
                Part::Text { text } => Some(text.as_str()),
                Part::ImageUrl { .. } => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// User or system content: a plain string, or input parts with images.
fn input_content(c: &Option<Content>) -> Value {
    match c {
        None => json!(""),
        Some(Content::Text(t)) => json!(t),
        Some(Content::Parts(parts)) => Value::Array(
            parts
                .iter()
                .map(|p| match p {
                    Part::Text { text } => json!({ "type": "input_text", "text": text }),
                    Part::ImageUrl { image_url } => json!({
                        "type": "input_image",
                        "image_url": image_url.url,
                        "detail": image_url.detail.as_deref().unwrap_or("auto"),
                    }),
                })
                .collect(),
        ),
    }
}

fn input_items(messages: &[Message]) -> (Option<String>, Vec<Value>) {
    // Leading system messages become `instructions`; any later ones stay in place.
    let lead = messages
        .iter()
        .take_while(|m| m.role == Role::System)
        .count();
    let instructions = (lead > 0).then(|| {
        messages[..lead]
            .iter()
            .map(|m| text_of(&m.content))
            .collect::<Vec<_>>()
            .join("\n\n")
    });
    let mut items = vec![];
    for m in &messages[lead..] {
        match m.role {
            Role::System | Role::User => {
                let role = if m.role == Role::System {
                    "system"
                } else {
                    "user"
                };
                items.push(json!({ "role": role, "content": input_content(&m.content) }));
            }
            Role::Assistant => {
                items.extend(m.reasoning_items.iter().cloned());
                let text = text_of(&m.content);
                if !text.is_empty() {
                    items.push(json!({ "role": "assistant", "content": text }));
                }
                for tc in &m.tool_calls {
                    items.push(json!({
                        "type": "function_call",
                        "call_id": tc.id,
                        "name": tc.function.name,
                        "arguments": tc.function.arguments,
                    }));
                }
            }
            Role::Tool => items.push(json!({
                "type": "function_call_output",
                "call_id": m.tool_call_id.clone().unwrap_or_default(),
                "output": text_of(&m.content),
            })),
        }
    }
    (instructions, items)
}

/// The `/responses` request body. The model always goes in the body (Azure too).
pub(crate) fn body(req: &ChatRequest, o: Opts) -> Value {
    let (instructions, input) = input_items(&req.messages);
    let mut b = Map::new();
    b.insert("model".into(), req.model.clone().into());
    if let Some(i) = instructions {
        b.insert("instructions".into(), i.into());
    }
    b.insert("input".into(), Value::Array(input));
    b.insert("stream".into(), true.into());
    if o.store_false {
        b.insert("store".into(), false.into());
    }
    if o.include_reasoning {
        b.insert("include".into(), json!(["reasoning.encrypted_content"]));
    }
    if !req.tools.is_empty() {
        let tools: Vec<Value> = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "name": t.function.name,
                    "description": t.function.description,
                    "parameters": t.function.parameters,
                    // Responses defaults to strict schemas, which ours aren't written for.
                    "strict": false,
                })
            })
            .collect();
        b.insert("tools".into(), Value::Array(tools));
        if let Some(tc) = &req.tool_choice {
            let v = match tc {
                ToolChoice::Auto => json!("auto"),
                ToolChoice::None => json!("none"),
                ToolChoice::Required => json!("required"),
                ToolChoice::Function(name) => json!({ "type": "function", "name": name }),
            };
            b.insert("tool_choice".into(), v);
        }
    }
    if let Some(n) = req.max_output {
        b.insert("max_output_tokens".into(), n.into());
    }
    if let Some(t) = req.temperature {
        b.insert("temperature".into(), json!(t));
    }
    Value::Object(b)
}

fn str_of<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

impl Accumulator {
    /// One Responses stream event (`data` of an SSE message).
    pub(crate) fn response_event(
        &mut self,
        data: &str,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), ProviderError> {
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            if data == "[DONE]" {
                self.done = true;
            }
            return Ok(());
        }
        let v: Value = serde_json::from_str(data)
            .map_err(|e| ProviderError::Decode(format!("bad stream event: {e}")))?;
        let kind = str_of(&v, "type").unwrap_or_default();
        match kind {
            "response.output_text.delta" | "response.refusal.delta" => {
                if let Some(t) = str_of(&v, "delta").filter(|t| !t.is_empty()) {
                    self.got_output = true;
                    self.text_streamed = true;
                    self.out.text.push_str(t);
                    emit(StreamEvent::TextDelta { text: t.into() });
                }
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                if let Some(t) = str_of(&v, "delta").filter(|t| !t.is_empty()) {
                    self.reasoning(t, emit);
                }
            }
            "response.reasoning_summary_part.added" => {
                // Separate summary paragraphs.
                if v.get("summary_index").and_then(Value::as_u64).unwrap_or(0) > 0 {
                    self.reasoning("\n\n", emit);
                }
            }
            "response.output_item.added" => {
                if let Some(item) = v.get("item") {
                    let at = v.get("output_index").and_then(Value::as_u64);
                    self.item_added(item, at, emit);
                }
            }
            "response.function_call_arguments.delta" => {
                let at = v.get("output_index").and_then(Value::as_u64);
                if let (Some(i), Some(d)) = (
                    at.and_then(|a| self.call_at.get(&a).copied()),
                    str_of(&v, "delta"),
                ) {
                    self.out.tool_calls[i].function.arguments.push_str(d);
                    self.got_output = true;
                    emit(StreamEvent::ToolCallDelta {
                        index: i as u32,
                        id: None,
                        name: None,
                        arguments: d.into(),
                    });
                }
            }
            "response.function_call_arguments.done" => {
                let at = v.get("output_index").and_then(Value::as_u64);
                if let (Some(i), Some(full)) = (
                    at.and_then(|a| self.call_at.get(&a).copied()),
                    str_of(&v, "arguments"),
                ) {
                    self.final_arguments(i, full, emit);
                }
            }
            "response.output_item.done" => {
                if let Some(item) = v.get("item") {
                    let at = v.get("output_index").and_then(Value::as_u64);
                    self.item_done(item, at, emit);
                }
            }
            "response.completed" | "response.incomplete" => {
                let r = v.get("response").unwrap_or(&Value::Null);
                self.finish_response(r);
            }
            "response.failed" => {
                let err = v
                    .get("response")
                    .and_then(|r| r.get("error"))
                    .filter(|e| !e.is_null())
                    .cloned()
                    .unwrap_or_else(|| json!({ "message": "the response failed" }));
                return Err(error_from_body(&err));
            }
            "error" => {
                let err = v.get("error").filter(|e| e.is_object()).unwrap_or(&v);
                return Err(error_from_body(err));
            }
            _ => {}
        }
        Ok(())
    }

    fn reasoning(&mut self, t: &str, emit: &mut dyn FnMut(StreamEvent)) {
        self.got_output = true;
        self.reasoning_streamed = true;
        self.out.reasoning.push_str(t);
        emit(StreamEvent::ReasoningDelta { text: t.into() });
    }

    fn item_added(&mut self, item: &Value, at: Option<u64>, emit: &mut dyn FnMut(StreamEvent)) {
        if str_of(item, "type") != Some("function_call") {
            return;
        }
        if at.is_some_and(|a| self.call_at.contains_key(&a)) || self.out.tool_calls.len() > 128 {
            return;
        }
        let i = self.out.tool_calls.len();
        let id = str_of(item, "call_id").unwrap_or_default().to_string();
        let name = str_of(item, "name").unwrap_or_default().to_string();
        let args = str_of(item, "arguments").unwrap_or_default().to_string();
        self.out.tool_calls.push(ToolCall {
            id: id.clone(),
            kind: "function".into(),
            function: FunctionCall {
                name: name.clone(),
                arguments: args.clone(),
            },
        });
        if let Some(a) = at {
            self.call_at.insert(a, i);
        }
        self.got_output = true;
        emit(StreamEvent::ToolCallDelta {
            index: i as u32,
            id: (!id.is_empty()).then_some(id),
            name: (!name.is_empty()).then_some(name),
            arguments: args,
        });
    }

    /// The complete arguments: emit whatever the deltas missed.
    fn final_arguments(&mut self, i: usize, full: &str, emit: &mut dyn FnMut(StreamEvent)) {
        let have = &mut self.out.tool_calls[i].function.arguments;
        if have == full {
            return;
        }
        if let Some(rest) = full.strip_prefix(have.as_str()) {
            let rest = rest.to_string();
            have.push_str(&rest);
            emit(StreamEvent::ToolCallDelta {
                index: i as u32,
                id: None,
                name: None,
                arguments: rest,
            });
        } else {
            *have = full.to_string();
        }
    }

    fn item_done(&mut self, item: &Value, at: Option<u64>, emit: &mut dyn FnMut(StreamEvent)) {
        match str_of(item, "type") {
            Some("function_call") => {
                if at.and_then(|a| self.call_at.get(&a)).is_none() {
                    self.item_added(item, at, emit);
                }
                let i = at
                    .and_then(|a| self.call_at.get(&a).copied())
                    .unwrap_or(self.out.tool_calls.len().saturating_sub(1));
                if let Some(tc) = self.out.tool_calls.get_mut(i) {
                    if let Some(id) = str_of(item, "call_id").filter(|s| !s.is_empty()) {
                        tc.id = id.into();
                    }
                    if let Some(n) = str_of(item, "name").filter(|s| !s.is_empty()) {
                        tc.function.name = n.into();
                    }
                }
                if let Some(full) = str_of(item, "arguments") {
                    self.final_arguments(i, full, emit);
                }
            }
            Some("reasoning") => {
                if !self.reasoning_streamed {
                    let summary: Vec<&str> = item
                        .get("summary")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|s| str_of(s, "text"))
                        .collect();
                    if !summary.is_empty() {
                        self.reasoning(&summary.join("\n\n"), emit);
                        self.reasoning_streamed = false;
                    }
                }
                // Only encrypted items can be sent back with `store: false`.
                if item.get("encrypted_content").is_some_and(|e| e.is_string()) {
                    let mut keep = Map::new();
                    for k in ["type", "id", "summary", "encrypted_content"] {
                        if let Some(x) = item.get(k) {
                            keep.insert(k.into(), x.clone());
                        }
                    }
                    if !keep.contains_key("summary") {
                        keep.insert("summary".into(), json!([]));
                    }
                    self.out.reasoning_items.push(Value::Object(keep));
                }
            }
            Some("message") if !self.text_streamed => {
                for part in item
                    .get("content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let Some(t) = str_of(part, "text").filter(|t| !t.is_empty()) {
                        self.got_output = true;
                        self.out.text.push_str(t);
                        emit(StreamEvent::TextDelta { text: t.into() });
                    }
                }
            }
            _ => {}
        }
    }

    fn finish_response(&mut self, r: &Value) {
        if let Some(u) = r.get("usage").and_then(parse_usage) {
            self.out.usage = Some(u);
        }
        let reason = match str_of(r, "status") {
            Some("incomplete") => match r
                .get("incomplete_details")
                .and_then(|d| str_of(d, "reason"))
            {
                Some("max_output_tokens") => "length",
                Some("content_filter") => "content_filter",
                _ => "incomplete",
            },
            _ if !self.out.tool_calls.is_empty() => "tool_calls",
            _ => "stop",
        };
        self.out.finish_reason = Some(reason.into());
        self.done = true;
    }

    /// A non-streamed Responses JSON body.
    pub(crate) fn whole_response(
        &mut self,
        body: &str,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), ProviderError> {
        let v: Value = serde_json::from_str(body)
            .map_err(|e| ProviderError::Decode(format!("bad JSON response: {e}")))?;
        if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
            return Err(error_from_body(err));
        }
        let output = v
            .get("output")
            .and_then(Value::as_array)
            .ok_or_else(|| ProviderError::Decode("response has no output".into()))?;
        for (n, item) in output.iter().enumerate() {
            self.item_done(item, Some(n as u64), emit);
        }
        self.finish_response(&v);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ImageUrl, ToolDef};

    fn run(events: &[Value]) -> (Accumulator, Vec<StreamEvent>) {
        let mut acc = Accumulator::default();
        let mut got = vec![];
        for e in events {
            acc.response_event(&e.to_string(), &mut |x| got.push(x))
                .unwrap();
        }
        (acc, got)
    }

    #[test]
    fn body_maps_every_message_kind() {
        let mut assistant = Message {
            role: Role::Assistant,
            content: Some(Content::Text("Reading it".into())),
            tool_calls: vec![ToolCall {
                id: "call_1".into(),
                kind: "function".into(),
                function: FunctionCall {
                    name: "read_file".into(),
                    arguments: r#"{"path":"index.html"}"#.into(),
                },
            }],
            tool_call_id: None,
            reasoning_items: vec![],
        };
        assistant.reasoning_items = vec![
            json!({"type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "enc"}),
        ];
        let req = ChatRequest {
            model: "gpt-6-luna".into(),
            messages: vec![
                Message::system("You are Kiln."),
                Message {
                    role: Role::User,
                    content: Some(Content::Parts(vec![
                        Part::Text {
                            text: "look".into(),
                        },
                        Part::ImageUrl {
                            image_url: ImageUrl {
                                url: "data:image/png;base64,AA".into(),
                                detail: None,
                            },
                        },
                    ])),
                    tool_calls: vec![],
                    tool_call_id: None,
                    reasoning_items: vec![],
                },
                assistant,
                Message {
                    role: Role::Tool,
                    content: Some(Content::Text("<html>".into())),
                    tool_calls: vec![],
                    tool_call_id: Some("call_1".into()),
                    reasoning_items: vec![],
                },
            ],
            tools: vec![ToolDef::function(
                "read_file",
                "Read",
                json!({"type": "object"}),
            )],
            tool_choice: Some(ToolChoice::Auto),
            max_output: Some(4000),
            ..Default::default()
        };
        let b = body(&req, Opts::default());
        assert_eq!(b["model"], "gpt-6-luna");
        assert_eq!(b["instructions"], "You are Kiln.");
        assert_eq!(b["store"], false);
        assert_eq!(b["include"][0], "reasoning.encrypted_content");
        assert_eq!(b["max_output_tokens"], 4000);
        assert_eq!(b["tools"][0]["name"], "read_file");
        assert_eq!(b["tools"][0]["strict"], false);
        assert_eq!(b["tool_choice"], "auto");
        let input = b["input"].as_array().unwrap();
        assert_eq!(input[0]["content"][1]["type"], "input_image");
        assert_eq!(input[1]["type"], "reasoning");
        assert_eq!(
            input[2],
            json!({"role": "assistant", "content": "Reading it"})
        );
        assert_eq!(input[3]["type"], "function_call");
        assert_eq!(input[3]["call_id"], "call_1");
        assert_eq!(
            input[4],
            json!({"type": "function_call_output", "call_id": "call_1", "output": "<html>"})
        );
        let plain = body(
            &req,
            Opts {
                include_reasoning: false,
                store_false: false,
            },
        );
        assert!(plain.get("include").is_none() && plain.get("store").is_none());
    }

    #[test]
    fn stream_with_reasoning_text_and_a_tool_call() {
        let (acc, got) = run(&[
            json!({"type": "response.created", "response": {"status": "in_progress"}}),
            json!({"type": "response.reasoning_summary_text.delta", "delta": "Need the file."}),
            json!({"type": "response.output_item.done", "output_index": 0, "item": {"type": "reasoning", "id": "rs_1", "summary": [{"type": "summary_text", "text": "Need the file."}], "encrypted_content": "gAAA"}}),
            json!({"type": "response.output_text.delta", "delta": "Let me "}),
            json!({"type": "response.output_text.delta", "delta": "look."}),
            json!({"type": "response.output_item.added", "output_index": 2, "item": {"type": "function_call", "call_id": "call_9", "name": "read_file", "arguments": ""}}),
            json!({"type": "response.function_call_arguments.delta", "output_index": 2, "delta": "{\"path\":"}),
            json!({"type": "response.function_call_arguments.done", "output_index": 2, "arguments": "{\"path\":\"a.css\"}"}),
            json!({"type": "response.completed", "response": {"status": "completed", "usage": {"input_tokens": 120, "input_tokens_details": {"cached_tokens": 100}, "output_tokens": 30, "output_tokens_details": {"reasoning_tokens": 12}}}}),
        ]);
        assert!(acc.done);
        let c = acc.finish();
        assert_eq!(c.text, "Let me look.");
        assert_eq!(c.reasoning, "Need the file.");
        assert_eq!(c.tool_calls[0].id, "call_9");
        assert_eq!(c.tool_calls[0].function.arguments, r#"{"path":"a.css"}"#);
        assert_eq!(c.finish_reason.as_deref(), Some("tool_calls"));
        let u = c.usage.unwrap();
        assert_eq!(
            (
                u.prompt_tokens,
                u.completion_tokens,
                u.cached_tokens,
                u.reasoning_tokens
            ),
            (120, 30, Some(100), Some(12))
        );
        assert_eq!(c.reasoning_items.len(), 1);
        assert_eq!(c.reasoning_items[0]["encrypted_content"], "gAAA");
        // The tail of the arguments missed by the deltas is still emitted.
        let args: String = got
            .iter()
            .filter_map(|e| match e {
                StreamEvent::ToolCallDelta { arguments, .. } => Some(arguments.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(args, r#"{"path":"a.css"}"#);
    }

    #[test]
    fn incomplete_failed_and_whole() {
        let (acc, _) = run(&[
            json!({"type": "response.incomplete", "response": {"status": "incomplete", "incomplete_details": {"reason": "max_output_tokens"}}}),
        ]);
        assert_eq!(acc.out.finish_reason.as_deref(), Some("length"));

        let mut acc = Accumulator::default();
        let e = acc
            .response_event(&json!({"type": "response.failed", "response": {"error": {"code": "rate_limit_exceeded", "message": "slow down"}}}).to_string(), &mut |_| {})
            .unwrap_err();
        assert!(matches!(e, ProviderError::RateLimited(_)));
        let e = acc
            .response_event(
                &json!({"type": "error", "code": "server_error", "message": "boom"}).to_string(),
                &mut |_| {},
            )
            .unwrap_err();
        assert!(matches!(e, ProviderError::Server(m) if m == "boom"));

        let mut acc = Accumulator::default();
        let body = json!({"status": "completed", "output": [
            {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "Hi"}]}
        ], "usage": {"input_tokens": 5, "output_tokens": 1}});
        acc.whole_response(&body.to_string(), &mut |_| {}).unwrap();
        let c = acc.finish();
        assert_eq!(
            (c.text.as_str(), c.finish_reason.as_deref()),
            ("Hi", Some("stop"))
        );
    }
}
