use serde::Serialize;

/// A failed model call. Messages never contain the API key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum ProviderError {
    #[error("invalid provider settings: {0}")]
    Invalid(String),
    #[error("couldn't reach the provider: {0}")]
    Network(String),
    #[error("the provider took too long: {0}")]
    Timeout(String),
    #[error("the provider rejected the key: {0}")]
    Auth(String),
    #[error("rate limited: {0}")]
    RateLimited(String),
    #[error("the provider rejected the request: {0}")]
    BadRequest(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("provider error: {0}")]
    Server(String),
    #[error("blocked by the provider's content filter: {0}")]
    ContentFilter(String),
    #[error("cancelled")]
    Cancelled,
    #[error("couldn't read the provider's response: {0}")]
    Decode(String),
    #[error("{0}")]
    PrivateNetworkBlocked(String),
}

impl ProviderError {
    /// Short code for the usage log.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid",
            Self::Network(_) => "network",
            Self::Timeout(_) => "timeout",
            Self::Auth(_) => "auth",
            Self::RateLimited(_) => "rate_limited",
            Self::BadRequest(_) => "bad_request",
            Self::NotFound(_) => "not_found",
            Self::Server(_) => "server",
            Self::ContentFilter(_) => "content_filter",
            Self::Cancelled => "cancelled",
            Self::Decode(_) => "decode",
            Self::PrivateNetworkBlocked(_) => "private_network",
        }
    }

    /// Worth retrying before any response byte was received.
    pub(crate) fn retryable(&self) -> bool {
        matches!(
            self,
            Self::Network(_) | Self::Timeout(_) | Self::RateLimited(_) | Self::Server(_)
        )
    }
}
