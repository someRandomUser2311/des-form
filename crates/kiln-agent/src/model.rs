//! What the loop needs from a model: one streamed chat call.

use std::future::Future;

use kiln_providers::{CallOutcome, ChatRequest, Client, StreamEvent};
use tokio_util::sync::CancellationToken;

pub trait ChatModel: Send + Sync {
    fn chat<'a>(
        &'a self,
        req: &'a ChatRequest,
        cancel: &'a CancellationToken,
        emit: &'a mut (dyn FnMut(StreamEvent) + Send),
    ) -> impl Future<Output = CallOutcome> + Send + 'a;
}

impl ChatModel for Client {
    fn chat<'a>(
        &'a self,
        req: &'a ChatRequest,
        cancel: &'a CancellationToken,
        emit: &'a mut (dyn FnMut(StreamEvent) + Send),
    ) -> impl Future<Output = CallOutcome> + Send + 'a {
        Client::chat(self, req, cancel, emit)
    }
}
