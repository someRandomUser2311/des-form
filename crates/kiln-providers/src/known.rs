//! Defaults for well-known models, used when the provider doesn't say.

use kiln_core::llm::TokenParam;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownModel {
    pub context_window: u32,
    pub token_param: TokenParam,
}

const MCT: TokenParam = TokenParam::MaxCompletionTokens;
const MT: TokenParam = TokenParam::MaxTokens;

/// Longest prefix wins. Names are matched lowercased, without a `vendor/` prefix.
const TABLE: &[(&str, u32, TokenParam)] = &[
    ("gpt-5", 400_000, MCT),
    ("gpt-4.1", 1_047_576, MT),
    ("gpt-4o", 128_000, MT),
    ("gpt-4-turbo", 128_000, MT),
    ("gpt-4-32k", 32_768, MT),
    ("gpt-4", 8_192, MT),
    ("gpt-35-turbo", 16_385, MT),
    ("gpt-3.5-turbo", 16_385, MT),
    ("o1", 200_000, MCT),
    ("o3", 200_000, MCT),
    ("o4-mini", 200_000, MCT),
    ("claude", 200_000, MT),
    ("gemini-1.5", 1_048_576, MT),
    ("gemini-2", 1_048_576, MT),
    ("gemini-3", 1_048_576, MT),
    ("llama-3.1", 128_000, MT),
    ("llama-3.2", 128_000, MT),
    ("llama-3.3", 128_000, MT),
    ("llama-4", 1_000_000, MT),
    ("mistral-large", 128_000, MT),
    ("mistral-small", 128_000, MT),
    ("deepseek", 128_000, MT),
    ("qwen", 128_000, MT),
];

pub fn lookup(name: &str) -> Option<KnownModel> {
    let lower = name.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    TABLE
        .iter()
        .filter(|(p, ..)| base.starts_with(p))
        .max_by_key(|(p, ..)| p.len())
        .map(|&(_, context_window, token_param)| KnownModel {
            context_window,
            token_param,
        })
}

/// Names that are clearly not chat models.
const NOT_CHAT: &[&str] = &[
    "embed",
    "whisper",
    "tts",
    "dall-e",
    "image",
    "moderation",
    "audio",
    "realtime",
    "transcribe",
    "rerank",
    "search",
    "babbage",
    "davinci",
    "instruct",
];

pub fn looks_like_chat_model(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !NOT_CHAT.iter().any(|w| lower.contains(w))
}

/// A model to run the connection test with when the user didn't name one:
/// prefer small well-known chat models, then any well-known one, then any chat model.
pub fn pick_test_model(ids: &[String]) -> Option<String> {
    const PREFERRED: &[&str] = &[
        "gpt-4o-mini",
        "gpt-4.1-mini",
        "gpt-4.1-nano",
        "gpt-4o",
        "gpt-4.1",
    ];
    let chat: Vec<&String> = ids.iter().filter(|m| looks_like_chat_model(m)).collect();
    for p in PREFERRED {
        if let Some(m) = chat
            .iter()
            .find(|m| m.to_ascii_lowercase().rsplit('/').next() == Some(p))
        {
            return Some((*m).clone());
        }
    }
    chat.iter()
        .find(|m| lookup(m).is_some_and(|k| k.token_param == TokenParam::MaxTokens))
        .or_else(|| chat.first())
        .map(|m| (*m).clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_a_chat_model() {
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            pick_test_model(&ids(&["text-embedding-3-small", "o3", "azure/gpt-4o-mini"]))
                .as_deref(),
            Some("azure/gpt-4o-mini")
        );
        assert_eq!(
            pick_test_model(&ids(&["text-embedding-3-small", "o3", "claude-sonnet-4"])).as_deref(),
            Some("claude-sonnet-4")
        );
        assert_eq!(
            pick_test_model(&ids(&["whisper-1", "my-model"])).as_deref(),
            Some("my-model")
        );
        assert_eq!(pick_test_model(&ids(&["whisper-1"])), None);
    }

    #[test]
    fn lookups() {
        assert_eq!(lookup("gpt-4o-mini").unwrap().context_window, 128_000);
        assert_eq!(
            lookup("azure/gpt-4.1-mini").unwrap().context_window,
            1_047_576
        );
        assert_eq!(lookup("GPT-4").unwrap().context_window, 8_192);
        assert_eq!(
            lookup("o3-mini").unwrap().token_param,
            TokenParam::MaxCompletionTokens
        );
        assert_eq!(lookup("my-custom-model"), None);
    }
}
