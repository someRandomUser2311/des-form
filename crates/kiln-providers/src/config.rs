use std::fmt;

use kiln_core::llm::ProviderKind;
use reqwest::Url;

use crate::ProviderError;

/// Used when an Azure provider doesn't set an API version (GA, supports tools,
/// vision and `stream_options`).
pub const DEFAULT_AZURE_API_VERSION: &str = "2024-10-21";

/// The API version for Azure's `/openai/responses` (deployment route) when the
/// provider's own version is too old for the Responses API.
pub const AZURE_RESPONSES_API_VERSION: &str = "2025-04-01-preview";

/// A secret string. `Debug` never prints it.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

/// Everything needed to call one provider. Built by the app from the store and
/// the secrets file for each call.
#[derive(Debug, Clone)]
pub struct ProviderConfig {
    pub name: String,
    pub kind: ProviderKind,
    /// OpenAI-compatible: base URL including the version path (e.g. `…/v1`).
    /// Azure: the resource endpoint, e.g. `https://my-res.openai.azure.com`.
    pub base_url: String,
    pub api_key: Option<Secret>,
    pub azure_api_version: Option<String>,
    pub azure_v1_route: bool,
    /// Extra headers. All values are treated as secrets.
    pub headers: Vec<(String, Secret)>,
    /// Allow loopback/private addresses and plain http.
    pub allow_private_network: bool,
}

impl ProviderConfig {
    /// The parsed base URL, checked for scheme rules.
    pub(crate) fn base(&self) -> Result<Url, ProviderError> {
        let mut raw = self.base_url.trim().trim_end_matches('/').to_string();
        if self.kind == ProviderKind::Azure {
            // Accept a pasted `…/openai` or `…/openai/v1` and keep the resource endpoint.
            for suffix in ["/openai/v1", "/openai"] {
                if let Some(s) = raw.strip_suffix(suffix) {
                    raw = s.to_string();
                    break;
                }
            }
        }
        let url = Url::parse(&raw).map_err(|e| ProviderError::Invalid(format!("base URL: {e}")))?;
        match url.scheme() {
            "https" => {}
            "http" if self.allow_private_network => {}
            "http" => {
                return Err(ProviderError::Invalid(
                    "plain http sends your key unencrypted; use https, or turn on \
                     \"Allow local network\" for a server on this machine or your LAN"
                        .into(),
                ));
            }
            s => {
                return Err(ProviderError::Invalid(format!(
                    "unsupported URL scheme {s}"
                )));
            }
        }
        if url.host_str().is_none_or(str::is_empty) {
            return Err(ProviderError::Invalid("base URL has no host".into()));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(ProviderError::Invalid(
                "put credentials in the API key field, not the URL".into(),
            ));
        }
        Ok(url)
    }

    fn api_version(&self) -> &str {
        self.azure_api_version
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or(DEFAULT_AZURE_API_VERSION)
    }

    fn join(&self, path: &str) -> Result<Url, ProviderError> {
        let base = self.base()?;
        let mut s = base.as_str().trim_end_matches('/').to_string();
        s.push_str(path);
        Url::parse(&s).map_err(|e| ProviderError::Invalid(e.to_string()))
    }

    /// Whether the model name goes in the request body (false for Azure deployments,
    /// where it is part of the URL).
    pub(crate) fn model_in_body(&self) -> bool {
        !(self.kind == ProviderKind::Azure && !self.azure_v1_route)
    }

    pub(crate) fn chat_url(&self, model: &str) -> Result<Url, ProviderError> {
        match (self.kind, self.azure_v1_route) {
            (ProviderKind::Openai, _) => self.join("/chat/completions"),
            (ProviderKind::Azure, true) => self.join("/openai/v1/chat/completions"),
            (ProviderKind::Azure, false) => {
                if model.is_empty() || model.contains(['/', '?', '#']) {
                    return Err(ProviderError::Invalid(format!(
                        "\"{model}\" isn't a valid Azure deployment name"
                    )));
                }
                let mut url = self.join("/openai/deployments")?;
                url.path_segments_mut()
                    .map_err(|_| ProviderError::Invalid("bad endpoint".into()))?
                    .push(model)
                    .push("chat")
                    .push("completions");
                url.query_pairs_mut()
                    .append_pair("api-version", self.api_version());
                Ok(url)
            }
        }
    }

    /// The Responses API endpoint. The model (or Azure deployment) always goes
    /// in the body.
    pub(crate) fn responses_url(&self) -> Result<Url, ProviderError> {
        match (self.kind, self.azure_v1_route) {
            (ProviderKind::Openai, _) => self.join("/responses"),
            (ProviderKind::Azure, true) => self.join("/openai/v1/responses"),
            (ProviderKind::Azure, false) => {
                // Only 2025-03-01-preview and later previews serve /responses.
                let v = self.api_version();
                let v = if v.contains("preview") && v >= "2025-03-01" {
                    v
                } else {
                    AZURE_RESPONSES_API_VERSION
                };
                let mut url = self.join("/openai/responses")?;
                url.query_pairs_mut().append_pair("api-version", v);
                Ok(url)
            }
        }
    }

    pub(crate) fn models_url(&self) -> Result<Url, ProviderError> {
        match (self.kind, self.azure_v1_route) {
            (ProviderKind::Openai, _) => self.join("/models"),
            (ProviderKind::Azure, true) => self.join("/openai/v1/models"),
            (ProviderKind::Azure, false) => {
                let mut url = self.join("/openai/models")?;
                url.query_pairs_mut()
                    .append_pair("api-version", self.api_version());
                Ok(url)
            }
        }
    }

    /// Remove every secret from a provider message before it is shown or stored.
    pub(crate) fn redact(&self, msg: &str) -> String {
        let mut out = msg.to_string();
        let secrets = self
            .api_key
            .iter()
            .chain(self.headers.iter().map(|(_, v)| v));
        for s in secrets {
            let s = s.expose().trim();
            if s.len() >= 6 {
                out = out.replace(s, "[redacted]");
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(kind: ProviderKind, base: &str) -> ProviderConfig {
        ProviderConfig {
            name: "t".into(),
            kind,
            base_url: base.into(),
            api_key: Some(Secret::new("sk-secret-123")),
            azure_api_version: None,
            azure_v1_route: false,
            headers: vec![],
            allow_private_network: false,
        }
    }

    #[test]
    fn urls() {
        let o = cfg(ProviderKind::Openai, "https://llm.example.com/v1/");
        assert_eq!(
            o.chat_url("x").unwrap().as_str(),
            "https://llm.example.com/v1/chat/completions"
        );
        assert_eq!(
            o.models_url().unwrap().as_str(),
            "https://llm.example.com/v1/models"
        );

        let mut a = cfg(ProviderKind::Azure, "https://res.openai.azure.com/openai/");
        assert_eq!(
            a.chat_url("gpt 4o").unwrap().as_str(),
            "https://res.openai.azure.com/openai/deployments/gpt%204o/chat/completions?api-version=2024-10-21"
        );
        assert!(a.chat_url("a/b").is_err());
        assert!(!a.model_in_body());
        a.azure_v1_route = true;
        assert_eq!(
            a.chat_url("gpt-4o").unwrap().as_str(),
            "https://res.openai.azure.com/openai/v1/chat/completions"
        );
        assert!(a.model_in_body());
        assert_eq!(
            a.responses_url().unwrap().as_str(),
            "https://res.openai.azure.com/openai/v1/responses"
        );
        a.azure_v1_route = false;
        assert_eq!(
            a.responses_url().unwrap().as_str(),
            "https://res.openai.azure.com/openai/responses?api-version=2025-04-01-preview"
        );
        a.azure_api_version = Some("2025-05-01-preview".into());
        assert!(
            a.responses_url()
                .unwrap()
                .as_str()
                .ends_with("api-version=2025-05-01-preview")
        );
        assert_eq!(
            o.responses_url().unwrap().as_str(),
            "https://llm.example.com/v1/responses"
        );
    }

    #[test]
    fn scheme_rules_and_redaction() {
        let mut c = cfg(ProviderKind::Openai, "http://localhost:4000");
        assert!(matches!(c.base(), Err(ProviderError::Invalid(_))));
        c.allow_private_network = true;
        assert!(c.base().is_ok());
        assert!(cfg(ProviderKind::Openai, "ftp://x").base().is_err());
        assert!(
            cfg(ProviderKind::Openai, "https://u:p@x.com")
                .base()
                .is_err()
        );
        assert_eq!(c.redact("bad key sk-secret-123!"), "bad key [redacted]!");
        assert_eq!(format!("{:?}", c.api_key), "Some(Secret(***))");
    }
}
