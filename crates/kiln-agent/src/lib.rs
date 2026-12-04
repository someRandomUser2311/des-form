//! The agent loop: tools, routing between model roles, limits and cancellation.

pub mod artifact;
mod fs;
mod model;
pub mod motion;
mod prompt;
pub mod route;
mod run;
pub mod tools;

pub use fs::{FileInfo, FolderFs, ProjectFs, writable};
pub use model::ChatModel;
pub use prompt::{CONTINUE_PROMPT, PromptInput, system_prompt};
pub use route::{Route, RouteInput, Routing, route};
pub use run::{
    AgentEvent, KeepGuard, KeptEdit, Observer, RunEndStatus, RunInput, RunLimits, RunOutcome,
    Scope, ToolResult, run,
};
pub use tools::{CommentReport, DesignDoc, ToolSet};
