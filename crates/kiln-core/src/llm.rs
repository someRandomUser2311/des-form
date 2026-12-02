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
