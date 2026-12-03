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
