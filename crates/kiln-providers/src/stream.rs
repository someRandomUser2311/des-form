//! Turns Chat Completions chunks (streamed or not) into `StreamEvent`s and a `Completion`.

use std::collections::HashMap;

use serde_json::Value;

use crate::{
    Completion, Content, FunctionCall, Message, Part, ProviderError, StreamEvent, ToolCall, Usage,
};

#[derive(Default)]
pub(crate) struct Accumulator {
    pub(crate) out: Completion,
    /// Set once any model output (text, reasoning, tool call) arrived.
    pub(crate) got_output: bool,
    pub(crate) done: bool,
    /// Responses API: tool-call index by output index.
    pub(crate) call_at: HashMap<u64, usize>,
    /// Responses API: text or reasoning arrived as deltas (so the final items
    /// don't repeat it).
    pub(crate) text_streamed: bool,
    pub(crate) reasoning_streamed: bool,
    /// Parse Responses API events instead of Chat Completions chunks.
    pub(crate) responses: bool,
}

pub(crate) fn parse_usage(v: &Value) -> Option<Usage> {
    let o = v.as_object()?;
    let n = |v: Option<&Value>| {
        v.and_then(Value::as_u64)
            .map(|n| n.min(u32::MAX as u64) as u32)
    };
    // Chat Completions names, then the Responses API's.
    let either = |a: &str, b: &str| o.get(a).or_else(|| o.get(b));
    let prompt = n(either("prompt_tokens", "input_tokens"))?;
    Some(Usage {
        prompt_tokens: prompt,
        completion_tokens: n(either("completion_tokens", "output_tokens")).unwrap_or(0),
        cached_tokens: n(either("prompt_tokens_details", "input_tokens_details")
            .and_then(|d| d.get("cached_tokens"))),
        reasoning_tokens: n(either("completion_tokens_details", "output_tokens_details")
            .and_then(|d| d.get("reasoning_tokens"))),
    })
}

/// Classify an `{"error": …}` object found in a 200 response or stream.
pub(crate) fn error_from_body(err: &Value) -> ProviderError {
    let msg = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("unknown error")
        .chars()
        .take(500)
        .collect::<String>();
    let code = err.get("code").and_then(Value::as_str).unwrap_or_default();
    if code.contains("content_filter") || code == "ResponsibleAIPolicyViolation" {
        ProviderError::ContentFilter(msg)
    } else if code.contains("rate_limit") || code == "429" {
        ProviderError::RateLimited(msg)
    } else {
        ProviderError::Server(msg)
    }
}

impl Accumulator {
    /// One SSE `data` payload, of whichever API the call used.
    pub(crate) fn event(
        &mut self,
        data: &str,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), ProviderError> {
        if self.responses {
            self.response_event(data, emit)
        } else {
            self.chunk(data, emit)
        }
    }

    /// Handle one Chat Completions SSE `data` payload.
    pub(crate) fn chunk(
        &mut self,
        data: &str,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), ProviderError> {
        let data = data.trim();
        if data == "[DONE]" {
            self.done = true;
            return Ok(());
        }
        if data.is_empty() {
            return Ok(());
        }
        let v: Value = serde_json::from_str(data)
            .map_err(|e| ProviderError::Decode(format!("bad stream chunk: {e}")))?;
        if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
            return Err(error_from_body(err));
        }
        if let Some(u) = v.get("usage").and_then(parse_usage) {
            self.out.usage = Some(u);
        }
        // Azure sends a first chunk with `prompt_filter_results` and no choices.
        let Some(choice) = v.get("choices").and_then(Value::as_array).and_then(|c| {
            c.iter()
                .find(|c| c.get("index").and_then(Value::as_u64).unwrap_or(0) == 0)
        }) else {
            return Ok(());
        };
        if let Some(delta) = choice.get("delta") {
            self.delta(delta, emit);
        }
        if let Some(r) = choice.get("finish_reason").and_then(Value::as_str) {
            self.out.finish_reason = Some(r.to_string());
        }
        Ok(())
    }

    fn delta(&mut self, delta: &Value, emit: &mut dyn FnMut(StreamEvent)) {
        if let Some(t) = delta
            .get("content")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
        {
            self.got_output = true;
            self.out.text.push_str(t);
            emit(StreamEvent::TextDelta {
                text: t.to_string(),
            });
        }
        // `reasoning_content` (DeepSeek, LiteLLM) or `reasoning` (OpenRouter, vLLM).
        let reasoning = delta
            .get("reasoning_content")
            .or_else(|| delta.get("reasoning"));
        if let Some(t) = reasoning.and_then(Value::as_str).filter(|t| !t.is_empty()) {
            self.got_output = true;
            self.out.reasoning.push_str(t);
            emit(StreamEvent::ReasoningDelta {
                text: t.to_string(),
            });
        }
        if let Some(calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for (pos, c) in calls.iter().enumerate() {
                let index = c.get("index").and_then(Value::as_u64).unwrap_or(pos as u64) as usize;
                if index > 128 {
                    continue;
                }
                while self.out.tool_calls.len() <= index {
                    self.out.tool_calls.push(ToolCall {
                        id: String::new(),
                        kind: "function".into(),
                        function: FunctionCall {
                            name: String::new(),
                            arguments: String::new(),
                        },
                    });
                }
                let tc = &mut self.out.tool_calls[index];
                let id = c
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                let f = c.get("function");
                let name = f
                    .and_then(|f| f.get("name"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                let args = f
                    .and_then(|f| f.get("arguments"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if let Some(id) = id {
                    tc.id = id.to_string();
                }
                if let Some(n) = name {
                    tc.function.name = n.to_string();
                }
                tc.function.arguments.push_str(args);
                self.got_output = true;
                emit(StreamEvent::ToolCallDelta {
                    index: index as u32,
                    id: id.map(str::to_string),
                    name: name.map(str::to_string),
                    arguments: args.to_string(),
                });
            }
        }
    }

    /// A non-streamed JSON response (some servers ignore `stream: true`).
    pub(crate) fn whole(
        &mut self,
        body: &str,
        emit: &mut dyn FnMut(StreamEvent),
    ) -> Result<(), ProviderError> {
        let v: Value = serde_json::from_str(body)
            .map_err(|e| ProviderError::Decode(format!("bad JSON response: {e}")))?;
        if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
            return Err(error_from_body(err));
        }
        self.out.usage = v.get("usage").and_then(parse_usage);
        let choice = v
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|c| c.first())
            .ok_or_else(|| ProviderError::Decode("response has no choices".into()))?;
        if let Some(m) = choice.get("message") {
            // Same shape as a delta, apart from tool call indexes.
            let mut m = m.clone();
            if let Some(calls) = m.get_mut("tool_calls").and_then(Value::as_array_mut) {
                for (i, c) in calls.iter_mut().enumerate() {
                    c["index"] = i.into();
                }
            }
            self.delta(&m, emit);
        }
        self.out.finish_reason = choice
            .get("finish_reason")
            .and_then(Value::as_str)
            .map(str::to_string);
        self.done = true;
        Ok(())
    }

    /// Drop tool calls that never got a name (malformed deltas).
    pub(crate) fn finish(mut self) -> Completion {
        self.out.tool_calls.retain(|t| !t.function.name.is_empty());
        for (i, t) in self.out.tool_calls.iter_mut().enumerate() {
            if t.id.is_empty() {
                t.id = format!("call_{i}");
            }
        }
        self.out
    }
}

/// Rough token estimate (≈4 characters per token; images count 765 tokens).
/// Used only when the provider reports nothing, and labelled as an estimate.
pub fn estimate_tokens(messages: &[Message], extra_chars: usize) -> u32 {
    let mut chars = extra_chars;
    let mut images = 0u32;
    for m in messages {
        chars += 4; // role and framing
        match &m.content {
            Some(Content::Text(t)) => chars += t.chars().count(),
            Some(Content::Parts(parts)) => {
                for p in parts {
                    match p {
                        Part::Text { text } => chars += text.chars().count(),
                        Part::ImageUrl { .. } => images += 1,
                    }
                }
            }
            None => {}
        }
        for t in &m.tool_calls {
            chars += t.function.name.len() + t.function.arguments.chars().count();
        }
    }
    (chars as u32).div_ceil(4) + images * 765
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(chunks: &[&str]) -> (Result<(), ProviderError>, Vec<StreamEvent>, Accumulator) {
        let mut acc = Accumulator::default();
        let mut events = vec![];
        let mut res = Ok(());
        for c in chunks {
            res = acc.chunk(c, &mut |e| events.push(e));
            if res.is_err() {
                break;
            }
        }
        (res, events, acc)
    }

    #[test]
    fn azure_stream_with_filter_chunk_and_usage() {
        let (res, events, acc) = run(&[
            r#"{"choices":[],"prompt_filter_results":[{"prompt_index":0,"content_filter_results":{}}]}"#,
            r#"{"choices":[{"index":0,"delta":{"role":"assistant","content":""},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"content":"Hel"},"content_filter_results":{}}]}"#,
            r#"{"choices":[{"index":0,"delta":{"content":"lo"},"finish_reason":"stop"}]}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":2,"prompt_tokens_details":{"cached_tokens":8},"completion_tokens_details":{"reasoning_tokens":0}}}"#,
            "[DONE]",
        ]);
        res.unwrap();
        assert!(acc.done);
        assert_eq!(events.len(), 2);
        let c = acc.finish();
        assert_eq!(c.text, "Hello");
        assert_eq!(c.finish_reason.as_deref(), Some("stop"));
        assert_eq!(
            c.usage,
            Some(Usage {
                prompt_tokens: 12,
                completion_tokens: 2,
                cached_tokens: Some(8),
                reasoning_tokens: Some(0)
            })
        );
    }

    #[test]
    fn tool_call_deltas_and_reasoning() {
        let (res, events, acc) = run(&[
            r#"{"choices":[{"index":0,"delta":{"reasoning_content":"think"}}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"report","arguments":""}}]}}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"status\":"}}]}}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"ok\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        ]);
        res.unwrap();
        assert_eq!(events.len(), 4);
        let c = acc.finish();
        assert_eq!(c.reasoning, "think");
        assert_eq!(c.tool_calls.len(), 1);
        assert_eq!(c.tool_calls[0].id, "call_1");
        assert_eq!(c.tool_calls[0].function.arguments, r#"{"status":"ok"}"#);
        assert_eq!(c.usage, None);
    }

    #[test]
    fn mid_stream_error_keeps_partial_text() {
        let (res, _, acc) = run(&[
            r#"{"choices":[{"index":0,"delta":{"content":"partial"}}]}"#,
            r#"{"error":{"message":"overloaded","code":"server_error"}}"#,
        ]);
        assert_eq!(res, Err(ProviderError::Server("overloaded".into())));
        assert_eq!(acc.out.text, "partial");
        let (res, _, _) = run(&[r#"{"error":{"message":"no","code":"content_filter"}}"#]);
        assert!(matches!(res, Err(ProviderError::ContentFilter(_))));
        let (res, _, _) = run(&["not json"]);
        assert!(matches!(res, Err(ProviderError::Decode(_))));
    }

    #[test]
    fn non_streamed_response() {
        let mut acc = Accumulator::default();
        let mut n = 0;
        acc.whole(
            r#"{"choices":[{"index":0,"message":{"role":"assistant","content":null,"tool_calls":[{"id":"a","type":"function","function":{"name":"f","arguments":"{}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":3,"completion_tokens":4}}"#,
            &mut |_| n += 1,
        )
        .unwrap();
        let c = acc.finish();
        assert_eq!(n, 1);
        assert_eq!(c.tool_calls[0].function.name, "f");
        assert_eq!(c.usage.unwrap().completion_tokens, 4);
    }

    #[test]
    fn estimates() {
        assert_eq!(estimate_tokens(&[Message::user("abcdefgh")], 0), 3);
        assert_eq!(estimate_tokens(&[], 9), 3);
    }
}
