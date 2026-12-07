//! Small enums shared by the store and the provider clients.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum ProviderKind {
    /// Any OpenAI-compatible Chat Completions endpoint (OpenAI, LiteLLM, vLLM, Ollama…).
    Openai,
    /// Azure OpenAI with an API key.
    Azure,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Openai => "openai",
            Self::Azure => "azure",
        }
    }
    pub fn parse(s: &str) -> Self {
        if s == "azure" {
            Self::Azure
        } else {
            Self::Openai
        }
    }
}

/// Which request field carries the output limit. Newer OpenAI reasoning models
/// reject `max_tokens`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum TokenParam {
    #[default]
    MaxTokens,
    MaxCompletionTokens,
}

impl TokenParam {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MaxTokens => "max_tokens",
            Self::MaxCompletionTokens => "max_completion_tokens",
        }
    }
    pub fn parse(s: &str) -> Self {
        if s == "max_completion_tokens" {
            Self::MaxCompletionTokens
        } else {
            Self::MaxTokens
        }
    }
}

/// Which OpenAI-style API a model is called through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum WireApi {
    /// `/chat/completions`: works with nearly every OpenAI-compatible server.
    #[default]
    ChatCompletions,
    /// `/responses`: OpenAI's newer API. Reasoning models can use tools while
    /// reasoning, and their reasoning carries from one tool step to the next.
    Responses,
}

impl WireApi {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ChatCompletions => "chat",
            Self::Responses => "responses",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "chat" => Some(Self::ChatCompletions),
            "responses" => Some(Self::Responses),
            _ => None,
        }
    }

    /// The API to try first when neither the user nor a past call chose one:
    /// Responses for OpenAI's reasoning families (o-series, gpt-5 and later,
    /// codex), Chat Completions for everything else.
    pub fn guess(model: &str) -> Self {
        let m = model.to_ascii_lowercase();
        // `azure/gpt-5`, `openai/o3-mini`: look at the last path segment.
        let m = m.rsplit('/').next().unwrap_or(&m);
        let o_series = m.len() >= 2
            && m.starts_with('o')
            && m[1..].chars().next().is_some_and(|c| c.is_ascii_digit());
        let gpt_n = m
            .strip_prefix("gpt-")
            .and_then(|r| r.chars().next())
            .and_then(|c| c.to_digit(10))
            .is_some_and(|n| n >= 5);
        if o_series || gpt_n || m.contains("codex") {
            Self::Responses
        } else {
            Self::ChatCompletions
        }
    }
}

/// Which kind of work a model is doing (requirements §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum AgentRole {
    /// First drafts, new sections, layout changes, restyles, plans.
    #[default]
    Lead,
    /// Small, scoped edits.
    Editor,
    /// Reads images.
    Vision,
    /// UI animation.
    Motion,
    /// Titles, labels, summaries, compaction.
    Utility,
}

impl AgentRole {
    pub const ALL: [AgentRole; 5] = [
        Self::Lead,
        Self::Editor,
        Self::Vision,
        Self::Motion,
        Self::Utility,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lead => "lead",
            Self::Editor => "editor",
            Self::Vision => "vision",
            Self::Motion => "motion",
            Self::Utility => "utility",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == s)
    }
    /// Display name, e.g. "Design lead".
    pub fn label(self) -> &'static str {
        match self {
            Self::Lead => "Design lead",
            Self::Editor => "Editor",
            Self::Vision => "Vision",
            Self::Motion => "Motion",
            Self::Utility => "Utility",
        }
    }
}

#[cfg(test)]
mod wire_tests {
    use super::WireApi;

    #[test]
    fn guesses() {
        for m in [
            "gpt-6-luna",
            "gpt-5",
            "o3-mini",
            "o1",
            "azure/gpt-5-mini",
            "gpt-5.1-codex",
        ] {
            assert_eq!(WireApi::guess(m), WireApi::Responses, "{m}");
        }
        for m in [
            "gpt-4o",
            "gpt-4.1-mini",
            "claude-sonnet",
            "llama-3.3-70b",
            "omni",
            "qwen2.5",
        ] {
            assert_eq!(WireApi::guess(m), WireApi::ChatCompletions, "{m}");
        }
    }
}
