//! Chat Completions request and response types (the subset Kiln uses).

use kiln_core::llm::{TokenParam, WireApi};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Content {
    Text(String),
    Parts(Vec<Part>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Part {
    Text { text: String },
    ImageUrl { image_url: ImageUrl },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ImageUrl {
    /// `https://…` or `data:image/png;base64,…`.
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Message {
    pub role: Role,
    #[serde(default)]
    pub content: Option<Content>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Responses API only: the model's reasoning items (opaque, encrypted) from
    /// the step that produced this assistant message. Sent back on the next
    /// step so a reasoning model keeps its train of thought between tool calls.
    /// Never sent to Chat Completions, never stored.
    #[serde(skip)]
    #[cfg_attr(feature = "specta", specta(skip))]
    pub reasoning_items: Vec<Value>,
}

impl Message {
    pub fn text(role: Role, text: impl Into<String>) -> Self {
        Self {
            role,
            content: Some(Content::Text(text.into())),
            tool_calls: vec![],
            tool_call_id: None,
            reasoning_items: vec![],
        }
    }
    pub fn system(text: impl Into<String>) -> Self {
        Self::text(Role::System, text)
    }
    pub fn user(text: impl Into<String>) -> Self {
        Self::text(Role::User, text)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type", default = "function_type")]
    pub kind: String,
    pub function: FunctionCall,
}

fn function_type() -> String {
    "function".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct FunctionCall {
    pub name: String,
    /// JSON text, exactly as the model produced it.
    pub arguments: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDef {
    #[serde(rename = "type")]
    pub kind: String,
    pub function: FunctionDef,
}

impl ToolDef {
    pub fn function(name: &str, description: &str, parameters: Value) -> Self {
        Self {
            kind: "function".into(),
            function: FunctionDef {
                name: name.into(),
                description: description.into(),
                parameters,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionDef {
    pub name: String,
    pub description: String,
    /// JSON Schema of the arguments.
    pub parameters: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolChoice {
    Auto,
    None,
    Required,
    Function(String),
}

impl Serialize for ToolChoice {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Auto => s.serialize_str("auto"),
            Self::None => s.serialize_str("none"),
            Self::Required => s.serialize_str("required"),
            Self::Function(name) => {
                serde_json::json!({ "type": "function", "function": { "name": name } }).serialize(s)
            }
        }
    }
}

/// One chat call. `model` is the model id, or the deployment name for Azure.
#[derive(Debug, Clone, Default)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolDef>,
    pub tool_choice: Option<ToolChoice>,
    pub max_output: Option<u32>,
    pub token_param: TokenParam,
    pub temperature: Option<f32>,
    /// Ask for `stream_options.include_usage`. Turned off for providers that
    /// reject it.
    pub stream_usage: bool,
    /// Which API to call.
    pub api: WireApi,
    /// Switch to the other API when the provider says this one can't serve the
    /// request (the model's API is on Auto). The switch is reported in `Learned`.
    pub api_fallback: bool,
}

impl ChatRequest {
    pub(crate) fn body(&self, model_in_body: bool) -> Value {
        let mut b = serde_json::json!({
            "messages": self.messages,
            "stream": true,
        });
        let o = b.as_object_mut().expect("object");
        if model_in_body {
            o.insert("model".into(), self.model.clone().into());
        }
        if self.stream_usage {
            o.insert(
                "stream_options".into(),
                serde_json::json!({ "include_usage": true }),
            );
        }
        if !self.tools.is_empty() {
            o.insert(
                "tools".into(),
                serde_json::to_value(&self.tools).expect("tools"),
            );
            if let Some(tc) = &self.tool_choice {
                o.insert(
                    "tool_choice".into(),
                    serde_json::to_value(tc).expect("tool_choice"),
                );
            }
        }
        if let Some(n) = self.max_output {
            o.insert(self.token_param.as_str().into(), n.into());
        }
        if let Some(t) = self.temperature {
            o.insert("temperature".into(), serde_json::json!(t));
        }
        b
    }
}

/// Token counts reported by the provider (or estimated, see `CallRecord::estimated`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Usage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub cached_tokens: Option<u32>,
    pub reasoning_tokens: Option<u32>,
}

/// Normalised streaming events, the same for every provider.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum StreamEvent {
    /// A failed attempt will be retried after `delay_ms`.
    #[serde(rename_all = "camelCase")]
    Retrying {
        attempt: u32,
        delay_ms: u32,
        reason: String,
    },
    TextDelta {
        text: String,
    },
    ReasoningDelta {
        text: String,
    },
    ToolCallDelta {
        index: u32,
        id: Option<String>,
        name: Option<String>,
        arguments: String,
    },
    Usage {
        usage: Usage,
    },
    Finish {
        reason: Option<String>,
    },
}

/// The assembled result of a call.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Completion {
    pub text: String,
    pub reasoning: String,
    pub tool_calls: Vec<ToolCall>,
    pub finish_reason: Option<String>,
    /// As reported by the provider; `None` if it reported nothing.
    pub usage: Option<Usage>,
    /// Responses API: reasoning items to send back with the next step.
    #[serde(skip)]
    #[cfg_attr(feature = "specta", specta(skip))]
    pub reasoning_items: Vec<Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_body() {
        let req = ChatRequest {
            model: "gpt-4o".into(),
            messages: vec![
                Message::user("hi"),
                Message {
                    role: Role::User,
                    content: Some(Content::Parts(vec![
                        Part::Text { text: "see".into() },
                        Part::ImageUrl {
                            image_url: ImageUrl {
                                url: "data:x".into(),
                                detail: None,
                            },
                        },
                    ])),
                    tool_calls: vec![],
                    tool_call_id: None,
                    reasoning_items: vec![],
                },
            ],
            tools: vec![ToolDef::function(
                "f",
                "d",
                serde_json::json!({"type": "object"}),
            )],
            tool_choice: Some(ToolChoice::Function("f".into())),
            max_output: Some(100),
            token_param: TokenParam::MaxCompletionTokens,
            temperature: None,
            stream_usage: true,
            ..Default::default()
        };
        let b = req.body(true);
        assert_eq!(b["model"], "gpt-4o");
        assert_eq!(b["stream_options"]["include_usage"], true);
        assert_eq!(b["max_completion_tokens"], 100);
        assert!(b.get("max_tokens").is_none());
        assert_eq!(b["tool_choice"]["function"]["name"], "f");
        assert_eq!(b["messages"][1]["content"][1]["type"], "image_url");
        assert_eq!(b["messages"][0]["content"], "hi");
        assert!(b["messages"][0].get("tool_calls").is_none());
        assert!(req.body(false).get("model").is_none());
    }
}
