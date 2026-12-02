//! End-to-end client tests against the in-process mockllm server.

use std::time::Duration;

use kiln_providers::*;
use mockllm::MockServer;
use tokio_util::sync::CancellationToken;

fn openai(server: &MockServer, key: &str) -> Client {
    Client::new(ProviderConfig {
        name: "Mock".into(),
        kind: ProviderKind::Openai,
        base_url: server.openai_base(),
        api_key: Some(Secret::new(key)),
        azure_api_version: None,
        azure_v1_route: false,
        headers: vec![],
        allow_private_network: true,
    })
    .unwrap()
}

fn azure(server: &MockServer, v1: bool) -> Client {
    Client::new(ProviderConfig {
        name: "Mock Azure".into(),
        kind: ProviderKind::Azure,
        base_url: server.azure_endpoint(),
        api_key: Some(Secret::new(mockllm::AZURE_KEY)),
        azure_api_version: Some("2024-10-21".into()),
        azure_v1_route: v1,
        headers: vec![],
        allow_private_network: true,
    })
    .unwrap()
}

fn req(model: &str, text: &str) -> ChatRequest {
    ChatRequest {
        model: model.into(),
        messages: vec![Message::user(text)],
        stream_usage: true,
        ..Default::default()
    }
}

async fn chat(c: &Client, r: &ChatRequest) -> (CallOutcome, Vec<StreamEvent>) {
    let mut events = vec![];
    let out = c
        .chat(r, &CancellationToken::new(), &mut |e| events.push(e))
        .await;
    (out, events)
}

#[tokio::test]
async fn openai_stream_reports_usage_and_ttft() {
    let s = MockServer::start(0).await.unwrap();
    let (out, events) = chat(
        &openai(&s, mockllm::OPENAI_KEY),
        &req("mock-gpt", "hi there"),
    )
    .await;
    assert_eq!(out.error, None);
    assert_eq!(
        out.completion.text,
        "Hello from mock-gpt. You said: hi there"
    );
    assert!(!out.record.estimated);
    assert!(out.record.usage.prompt_tokens > 0);
    assert_eq!(out.record.usage.completion_tokens, 7);
    assert!(out.record.ttft_ms.is_some());
    assert_eq!(out.record.learned.stream_usage, Some(true));
    assert!(matches!(events.last(), Some(StreamEvent::Finish { reason: Some(r) }) if r == "stop"));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, StreamEvent::Usage { .. }))
    );
}

#[tokio::test]
async fn azure_routes() {
    let s = MockServer::start(0).await.unwrap();
    for v1 in [false, true] {
        let (out, _) = chat(&azure(&s, v1), &req("mock-gpt", "hello")).await;
        assert_eq!(out.error, None, "v1={v1}");
        assert!(out.completion.text.starts_with("Hello from mock-gpt"));
        assert!(!out.record.estimated);
    }
    let reqs = s.state.requests();
    assert_eq!(reqs[0].path, "/openai/deployments/chat/completions");
    assert!(reqs[0].body.get("model").is_none());
    assert_eq!(reqs[1].body["model"], "mock-gpt");
    let (out, _) = chat(&azure(&s, false), &req("no-such-deployment", "x")).await;
    assert!(matches!(out.error, Some(ProviderError::NotFound(m)) if m.contains("deployment name")));
}

#[tokio::test]
async fn bad_key_is_auth_error() {
    let s = MockServer::start(0).await.unwrap();
    let c = openai(&s, "sk-wrong-key-123");
    let (out, _) = chat(&c, &req("mock-gpt", "hi")).await;
    assert!(matches!(out.error, Some(ProviderError::Auth(_))));
    assert_eq!(out.record.http_status, Some(401));
    assert_eq!(out.record.retries, 0);
    assert!(matches!(
        c.list_models(&CancellationToken::new()).await,
        Err(ProviderError::Auth(_))
    ));
}

#[tokio::test]
async fn retries_429_honouring_retry_after() {
    let s = MockServer::start(0).await.unwrap();
    let t = std::time::Instant::now();
    let (out, events) = chat(&openai(&s, mockllm::OPENAI_KEY), &req("mock-429", "hi")).await;
    assert_eq!(out.error, None);
    assert_eq!(out.record.retries, 1);
    assert!(t.elapsed() >= Duration::from_millis(950));
    assert!(matches!(
        &events[0],
        StreamEvent::Retrying {
            attempt: 1,
            delay_ms: 1000,
            ..
        }
    ));
}

#[tokio::test]
async fn adapts_to_providers_without_stream_usage() {
    let s = MockServer::start(0).await.unwrap();
    let (out, _) = chat(&openai(&s, mockllm::OPENAI_KEY), &req("mock-nousage", "hi")).await;
    assert_eq!(out.error, None);
    assert_eq!(out.record.retries, 0);
    assert!(out.record.estimated);
    assert!(out.record.usage.prompt_tokens > 0);
    assert_eq!(out.record.learned.stream_usage, Some(false));
    let reqs = s.state.requests();
    assert!(reqs[0].body.get("stream_options").is_some());
    assert!(reqs[1].body.get("stream_options").is_none());
}

#[tokio::test]
async fn switches_to_max_completion_tokens() {
    let s = MockServer::start(0).await.unwrap();
    let r = ChatRequest {
        max_output: Some(200),
        ..req("mock-reasoning", "hi")
    };
    let (out, events) = chat(&openai(&s, mockllm::OPENAI_KEY), &r).await;
    assert_eq!(out.error, None);
    assert_eq!(
        out.record.learned.token_param,
        Some(TokenParam::MaxCompletionTokens)
    );
    assert_eq!(out.completion.reasoning, "Thinking about it.");
    assert_eq!(out.record.usage.reasoning_tokens, Some(3));
    assert!(matches!(events[0], StreamEvent::ReasoningDelta { .. }));
    assert_eq!(s.state.requests()[1].body["max_completion_tokens"], 200);
}

#[tokio::test]
async fn mid_stream_error_keeps_partial_output() {
    let s = MockServer::start(0).await.unwrap();
    let (out, _) = chat(
        &openai(&s, mockllm::OPENAI_KEY),
        &req("mock-midstream-error", "hi"),
    )
    .await;
    assert!(matches!(out.error, Some(ProviderError::Server(_))));
    assert_eq!(out.completion.text, "Hello from mock-midstream-error.");
    assert_eq!(out.record.retries, 0);
    assert!(out.record.estimated);
}

#[tokio::test]
async fn cancel_mid_stream() {
    let s = MockServer::start(0).await.unwrap();
    let c = openai(&s, mockllm::OPENAI_KEY);
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        trigger.cancel();
    });
    let mut n = 0;
    let out = c
        .chat(&req("mock-slow", "go"), &cancel, &mut |_| n += 1)
        .await;
    assert_eq!(out.error, Some(ProviderError::Cancelled));
    assert!(n >= 2, "some words arrived before cancel");
    assert!(!out.completion.text.is_empty());
    assert!(out.record.latency_ms < 1500);
    assert!(out.record.estimated);
    assert_eq!(out.record.learned.stream_usage, None);
}

#[tokio::test]
async fn private_network_needs_opt_in() {
    let s = MockServer::start(0).await.unwrap();
    let c = Client::new(ProviderConfig {
        name: "x".into(),
        kind: ProviderKind::Openai,
        base_url: s.openai_base().replace("http://", "https://"),
        api_key: None,
        azure_api_version: None,
        azure_v1_route: false,
        headers: vec![],
        allow_private_network: false,
    })
    .unwrap();
    let (out, _) = chat(&c, &req("mock-gpt", "hi")).await;
    assert!(matches!(
        out.error,
        Some(ProviderError::PrivateNetworkBlocked(_))
    ));
    assert_eq!(s.state.requests().len(), 0);
}

#[tokio::test]
async fn unknown_model_is_not_found() {
    let s = MockServer::start(0).await.unwrap();
    let (out, _) = chat(&openai(&s, mockllm::OPENAI_KEY), &req("nope", "hi")).await;
    assert!(matches!(out.error, Some(ProviderError::NotFound(_))));
}

async fn run_test(c: &Client, model: &str) -> TestReport {
    test_connection(
        c,
        Some(model),
        TokenParam::MaxTokens,
        &CancellationToken::new(),
        &mut |_| {},
    )
    .await
}

#[tokio::test]
async fn connection_test_all_green() {
    let s = MockServer::start(0).await.unwrap();
    for c in [openai(&s, mockllm::OPENAI_KEY), azure(&s, false)] {
        let r = run_test(&c, "mock-gpt").await;
        assert!(r.all_ok(), "{:?}", r.checks);
        assert_eq!(r.checks.len(), 4);
        assert!(r.models.contains(&"mock-gpt".to_string()));
        assert_eq!(r.calls.len(), 3);
        assert_eq!(r.learned.stream_usage, Some(true));
    }
}

#[tokio::test]
async fn connection_test_reports_missing_capabilities() {
    let s = MockServer::start(0).await.unwrap();
    let c = openai(&s, mockllm::OPENAI_KEY);
    let r = run_test(&c, "mock-notools").await;
    assert_eq!(r.check(CheckKind::Tools).unwrap().ok, Some(false));
    assert_eq!(r.check(CheckKind::Vision).unwrap().ok, Some(true));
    let r = run_test(&c, "mock-novision").await;
    assert_eq!(r.check(CheckKind::Tools).unwrap().ok, Some(true));
    let v = r.check(CheckKind::Vision).unwrap();
    assert_eq!(v.ok, Some(false));
    assert!(v.detail.contains("didn't see"));
    let r = run_test(&c, "mock-nousage").await;
    assert!(r.all_ok());
    assert_eq!(r.learned.stream_usage, Some(false));
    // Bad key: stops after the auth check.
    let r = run_test(&openai(&s, "sk-bad-key-0000"), "mock-gpt").await;
    assert_eq!(r.checks.len(), 1);
    assert_eq!(r.checks[0].ok, Some(false));
}
