//! OpenAI-compatible and Azure OpenAI clients (Chat Completions and Responses): streaming, retries,
//! usage capture and the connection test.
//!
//! Nothing in this crate logs request or response content, or any secret. Errors
//! carry provider messages with the API key redacted.

mod client;
mod config;
mod error;
pub mod known;
mod net;
mod responses;
mod sse;
mod stream;
mod test_conn;
mod types;

pub use client::{CallOutcome, CallRecord, Client, Learned};
pub use config::{DEFAULT_AZURE_API_VERSION, ProviderConfig, Secret};
pub use error::ProviderError;
pub use kiln_core::llm::{ProviderKind, TokenParam, WireApi};
pub use stream::estimate_tokens;
pub use test_conn::{Check, CheckKind, TEST_IMAGE_PNG_BASE64, TestReport, test_connection};
pub use types::{
    ChatRequest, Completion, Content, FunctionCall, FunctionDef, ImageUrl, Message, Part, Role,
    StreamEvent, ToolCall, ToolChoice, ToolDef, Usage,
};
