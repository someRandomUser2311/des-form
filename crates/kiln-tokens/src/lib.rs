//! Token estimation and context accounting for the context meter and compaction.
//!
//! Counts are local estimates: OpenAI's own encodings for OpenAI models, and
//! one of them times a family factor for everything else. The chat corrects
//! them with the ratio between what the provider reported and what we
//! estimated for the same request ([`calibrate`]).

use std::fmt;

use tiktoken_rs::CoreBPE;

/// Tokenizer family of a model, from its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// GPT-4o, GPT-4.1, GPT-5, o-series.
    O200k,
    /// GPT-4, GPT-3.5.
    Cl100k,
    Claude,
    Gemini,
    Llama,
    Mistral,
    Other,
}

impl Family {
    /// Guess from a model or deployment name, e.g. `azure/gpt-4o-mini`,
    /// `anthropic.claude-sonnet-4`, `llama-3.3-70b`.
    pub fn of(model: &str) -> Self {
        let lower = model.to_ascii_lowercase();
        let name = lower.rsplit('/').next().unwrap_or(&lower);
        let has = |s: &str| name.contains(s);
        if has("claude") {
            Self::Claude
        } else if has("gemini") || has("gemma") {
            Self::Gemini
        } else if has("llama") || has("qwen") || has("deepseek") || has("phi-") {
            Self::Llama
        } else if has("mistral") || has("mixtral") || has("codestral") || has("ministral") {
            Self::Mistral
        } else if has("gpt-4o")
            || has("gpt-4.1")
            || has("gpt-4.5")
            || has("gpt-5")
            || has("gpt-oss")
            || has("chatgpt")
            || ["o1", "o3", "o4"].iter().any(|p| {
                name.strip_prefix(p)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
            })
        {
            Self::O200k
        } else if has("gpt-4") || has("gpt-3.5") || has("gpt-35") {
            Self::Cl100k
        } else {
            Self::Other
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::O200k => "o200k",
            Self::Cl100k => "cl100k",
            Self::Claude => "claude",
            Self::Gemini => "gemini",
            Self::Llama => "llama",
            Self::Mistral => "mistral",
            Self::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "o200k" => Self::O200k,
            "cl100k" => Self::Cl100k,
            "claude" => Self::Claude,
            "gemini" => Self::Gemini,
            "llama" => Self::Llama,
            "mistral" => Self::Mistral,
            "other" => Self::Other,
            _ => return None,
        })
    }

    /// Whether counts come from the model's own tokenizer.
    pub fn exact(self) -> bool {
        matches!(self, Self::O200k | Self::Cl100k)
    }

    fn base(self) -> (&'static CoreBPE, f32) {
        let o200k = tiktoken_rs::o200k_base_singleton;
        let cl100k = tiktoken_rs::cl100k_base_singleton;
        match self {
            Self::O200k => (o200k(), 1.0),
            Self::Cl100k => (cl100k(), 1.0),
            // Claude's tokenizer splits English and code into ~15% more pieces.
            Self::Claude => (cl100k(), 1.15),
            Self::Gemini => (o200k(), 1.05),
            Self::Llama => (cl100k(), 1.0),
            Self::Mistral => (cl100k(), 1.12),
            Self::Other => (o200k(), 1.0),
        }
    }
}

impl fmt::Display for Family {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Texts longer than this are sampled: the first part is encoded and the
/// count scaled by length, which keeps a huge file from stalling the meter.
const SAMPLE_BYTES: usize = 256 * 1024;

/// Estimated tokens in `text` for a model of `family`.
pub fn count(text: &str, family: Family) -> u32 {
    if text.is_empty() {
        return 0;
    }
    let (bpe, factor) = family.base();
    let n = if text.len() > SAMPLE_BYTES {
        let mut cut = SAMPLE_BYTES;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        let part = bpe.encode_ordinary(&text[..cut]).len() as f64;
        part * text.len() as f64 / cut as f64
    } else {
        bpe.encode_ordinary(text).len() as f64
    };
    (n * f64::from(factor)).ceil() as u32
}

/// Framing tokens per chat message (role, separators).
pub const PER_MESSAGE: u32 = 4;
/// Framing tokens for the reply's start.
pub const PER_REQUEST: u32 = 3;
/// One image at high detail (a 1024×1024 image in 512 px tiles).
pub const PER_IMAGE: u32 = 765;
/// What a Vision description of one image usually adds instead.
pub const PER_DESCRIBED_IMAGE: u32 = 250;
/// Reply space when the model doesn't say how much it can write.
pub const DEFAULT_RESERVE: u32 = 8192;

/// Space to keep free for the reply.
pub fn reply_reserve(max_output: Option<u32>, window: u32) -> u32 {
    max_output
        .unwrap_or(DEFAULT_RESERVE)
        .min(window / 4)
        .max(256)
}

/// Where the tokens of the next request go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Breakdown {
    /// System prompt, role instructions and tool definitions.
    pub system: u32,
    /// The design system's guide and tokens, as read through the tool.
    pub design_system: u32,
    /// Project files the agent read into the chat.
    pub files: u32,
    /// Messages (or the compacted summary and recent turns) and the new prompt.
    pub history: u32,
    /// Images and selected elements' source sent with the next message.
    pub attachments: u32,
    /// Kept free for the reply.
    pub reserve: u32,
}

impl Breakdown {
    /// Tokens the request itself takes (without the reply reserve).
    pub fn used(&self) -> u32 {
        self.system + self.design_system + self.files + self.history + self.attachments
    }

    /// Scale every part by the provider's ratio for this chat.
    pub fn scaled(self, ratio: f32) -> Self {
        let s = |n: u32| (n as f32 * ratio).round() as u32;
        Self {
            system: s(self.system),
            design_system: s(self.design_system),
            files: s(self.files),
            history: s(self.history),
            attachments: s(self.attachments),
            reserve: self.reserve,
        }
    }
}

/// Percent of `window` that `used` takes, rounded to one decimal.
pub fn percent(used: u32, window: u32) -> f32 {
    if window == 0 {
        return 0.0;
    }
    (used as f32 / window as f32 * 1000.0).round() / 10.0
}

/// The ratio reported ÷ estimated for one request, or None when the request
/// was too small to say much or the numbers look wrong.
pub fn calibrate(estimated: u32, reported: u32) -> Option<f32> {
    if estimated < 200 || reported == 0 {
        return None;
    }
    let r = reported as f32 / estimated as f32;
    (0.4..=3.0).contains(&r).then_some(r)
}

/// Fold a new ratio into the chat's running one.
pub fn blend(old: Option<f32>, new: f32) -> f32 {
    let r = old.map_or(new, |o| (o + new) / 2.0);
    (r * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families() {
        assert_eq!(Family::of("gpt-4o-mini"), Family::O200k);
        assert_eq!(Family::of("azure/gpt-4.1"), Family::O200k);
        assert_eq!(Family::of("o3-mini"), Family::O200k);
        assert_eq!(Family::of("o1"), Family::O200k);
        assert_eq!(Family::of("gpt-4-turbo"), Family::Cl100k);
        assert_eq!(Family::of("gpt-35-turbo"), Family::Cl100k);
        assert_eq!(Family::of("anthropic/claude-sonnet-4-5"), Family::Claude);
        assert_eq!(Family::of("gemini-2.5-pro"), Family::Gemini);
        assert_eq!(Family::of("llama-3.3-70b"), Family::Llama);
        assert_eq!(Family::of("mistral-large"), Family::Mistral);
        assert_eq!(Family::of("mock-agent"), Family::Other);
        assert_eq!(Family::of("solo3-model"), Family::Other);
        for f in [Family::O200k, Family::Claude, Family::Other] {
            assert_eq!(Family::parse(f.as_str()), Some(f));
        }
    }

    #[test]
    fn counts() {
        assert_eq!(count("", Family::O200k), 0);
        assert_eq!(count("hello world", Family::O200k), 2);
        assert_eq!(count("hello world", Family::Cl100k), 2);
        // Factor families round up.
        assert_eq!(count("hello world", Family::Claude), 3);
        let html =
            "<section class=\"hero\"><h1 class=\"title\">Small-batch coffee</h1></section>\n"
                .repeat(50);
        let n = count(&html, Family::O200k);
        assert!((600..1200).contains(&n), "{n}");
        // Sampling keeps long texts close to the full count.
        let long = "The quick brown fox jumps over the lazy dog. ".repeat(12_000);
        let full = tiktoken_rs::o200k_base_singleton()
            .encode_ordinary(&long)
            .len() as f64;
        let est = count(&long, Family::O200k) as f64;
        assert!((est / full - 1.0).abs() < 0.02, "{est} vs {full}");
    }

    #[test]
    fn breakdown_and_calibration() {
        let b = Breakdown {
            system: 1000,
            design_system: 500,
            files: 2000,
            history: 1500,
            attachments: 0,
            reserve: 8192,
        };
        assert_eq!(b.used(), 5000);
        assert_eq!(percent(b.used(), 128_000), 3.9);
        assert_eq!(percent(1, 0), 0.0);
        assert_eq!(b.scaled(1.2).used(), 6000);
        assert_eq!(b.scaled(1.2).reserve, 8192);
        assert_eq!(calibrate(100, 120), None);
        assert_eq!(calibrate(1000, 1200), Some(1.2));
        assert_eq!(calibrate(1000, 10_000), None);
        assert_eq!(blend(None, 1.2), 1.2);
        assert_eq!(blend(Some(1.0), 1.2), 1.1);
        assert_eq!(reply_reserve(None, 128_000), 8192);
        assert_eq!(reply_reserve(Some(4096), 128_000), 4096);
        assert_eq!(reply_reserve(None, 8000), 2000);
    }
}
