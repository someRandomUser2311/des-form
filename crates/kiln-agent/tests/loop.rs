//! The agent loop against the scripted `mock-agent` model.

use kiln_agent::*;
use kiln_providers::{
    CallOutcome, Client, Message, ProviderConfig, ProviderKind, Role, Secret, TokenParam,
};
use mockllm::MockServer;
use tokio_util::sync::CancellationToken;

fn client(server: &MockServer) -> Client {
    Client::new(ProviderConfig {
        name: "Mock".into(),
        kind: ProviderKind::Openai,
        base_url: server.openai_base(),
        api_key: Some(Secret::new(mockllm::OPENAI_KEY)),
        azure_api_version: None,
        azure_v1_route: false,
        headers: vec![],
        allow_private_network: true,
    })
    .unwrap()
}

#[derive(Default)]
struct Log {
    events: Vec<AgentEvent>,
    calls: u32,
    cancel_on_tool: Option<(String, CancellationToken)>,
}

impl Observer for Log {
    fn event(&mut self, ev: AgentEvent) {
        if let (Some((path, token)), AgentEvent::ToolPending { path: Some(p), .. }) =
            (&self.cancel_on_tool, &ev)
            && p == path
        {
            token.cancel();
        }
        self.events.push(ev);
    }
    fn call(&mut self, _step: u32, _out: &CallOutcome) {
        self.calls += 1;
    }
}

impl Log {
    fn finished(&self) -> Vec<&ToolResult> {
        self.events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::ToolFinished { result } => Some(result),
                _ => None,
            })
            .collect()
    }
}

fn input(prompt: &str, use_tools: bool, history: Vec<Message>) -> RunInput {
    RunInput {
        system: "You are a test agent.".into(),
        history,
        prompt: Message::user(prompt),
        model: "mock-agent".into(),
        token_param: TokenParam::default(),
        max_output: None,
        temperature: None,
        stream_usage: true,
        api: Default::default(),
        api_fallback: false,
        use_tools,
        tool_set: ToolSet::Full,
        scope: None,
        keep: None,
        comments: false,
        limits: RunLimits::default(),
    }
}

fn design() -> DesignDoc {
    DesignDoc {
        name: "Ember".into(),
        guide: "Warm and calm.".into(),
        tokens: ":root{--accent:#b4532a}".into(),
    }
}

#[tokio::test]
async fn builds_then_edits_with_edit_file() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let fs = FolderFs::new(dir.path());
    let c = client(&server);
    let cancel = CancellationToken::new();
    let ds = design();

    let mut log = Log::default();
    let out = run(
        &c,
        &fs,
        Some(&ds),
        input("A landing page for a coffee roaster", true, vec![]),
        &cancel,
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done, "{out:?}");
    assert_eq!(out.steps, 4);
    assert_eq!(out.written, vec!["index.html", "styles.css"]);
    assert!(out.final_text.contains("Ember & Oak"));
    assert!(out.prompt_tokens > 0 && out.completion_tokens > 0);
    let names: Vec<_> = log
        .finished()
        .iter()
        .map(|r| (r.name.as_str(), r.ok))
        .collect();
    assert_eq!(
        names,
        [
            ("read_design_system", true),
            ("write_file", true),
            ("write_file", true)
        ]
    );
    assert!(log.finished()[1].added > 20 && log.finished()[1].removed == 0);
    assert!(
        log.finished()[1].args.contains("chars]"),
        "long content trimmed in stored args"
    );
    assert!(
        log.events.iter().any(
            |e| matches!(e, AgentEvent::ToolPending { path: Some(p), .. } if p == "index.html")
        )
    );
    assert!(dir.path().join("index.html").exists() && dir.path().join("styles.css").exists());
    assert_eq!(log.calls, 4);

    // Second turn: history from the first, then an edit.
    let reqs = server.state.requests();
    let first_history: Vec<Message> = vec![
        Message::user("A landing page for a coffee roaster"),
        Message::text(Role::Assistant, out.final_text),
    ];
    assert!(
        reqs.last().unwrap().body["messages"]
            .as_array()
            .unwrap()
            .len()
            >= 8
    );

    let mut log = Log::default();
    let out = run(
        &c,
        &fs,
        Some(&ds),
        input("Add a Journal link to the nav", true, first_history),
        &cancel,
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done, "{out:?}");
    let names: Vec<_> = log
        .finished()
        .iter()
        .map(|r| (r.name.as_str(), r.ok))
        .collect();
    assert_eq!(names, [("read_file", true), ("edit_file", true)]);
    assert_eq!((log.finished()[1].added, log.finished()[1].removed), (1, 0));
    let html = std::fs::read_to_string(dir.path().join("index.html")).unwrap();
    assert!(
        html.contains("      <a href=\"#journal\">Journal</a>\n    </nav>"),
        "{html}"
    );
    assert_eq!(out.written, vec!["index.html"]);
}

#[tokio::test]
async fn artifact_fallback_without_tools() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let fs = FolderFs::new(dir.path());
    let mut log = Log::default();
    let out = run(
        &client(&server),
        &fs,
        None,
        input("A coffee page", false, vec![]),
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done);
    assert_eq!(out.steps, 1);
    assert_eq!(out.written, vec!["index.html", "styles.css"]);
    let css = std::fs::read_to_string(dir.path().join("styles.css")).unwrap();
    assert!(css.starts_with(":root") && !css.contains("```"));
    assert!(server.state.requests()[0].body.get("tools").is_none());
}

#[tokio::test]
async fn cancel_mid_tool_stream_keeps_files_and_history_consistent() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let fs = FolderFs::new(dir.path());
    let cancel = CancellationToken::new();
    // Cancel as soon as the styles.css write starts streaming.
    let mut log = Log {
        cancel_on_tool: Some(("styles.css".into(), cancel.clone())),
        ..Default::default()
    };
    let out = run(
        &client(&server),
        &fs,
        None,
        input("A coffee page [slow]", true, vec![]),
        &cancel,
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Cancelled, "{out:?}");
    // index.html was written; the styles.css call was cut off mid-stream and never ran.
    assert_eq!(out.written, vec!["index.html"]);
    assert!(dir.path().join("index.html").exists() && !dir.path().join("styles.css").exists());
    assert_eq!(log.finished().len(), 1);
    // The last assistant message has no dangling tool calls.
    match log
        .events
        .iter()
        .rev()
        .find(|e| matches!(e, AgentEvent::AssistantMessage { .. }))
    {
        Some(AgentEvent::AssistantMessage {
            tool_calls, step, ..
        }) => assert!(tool_calls.len() == 1 && *step == 1),
        e => panic!("{e:?}"),
    }
}

#[tokio::test]
async fn step_limit_stops_a_looping_model() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let fs = FolderFs::new(dir.path());
    let mut log = Log::default();
    let mut inp = input("loop forever", true, vec![]);
    inp.limits = RunLimits {
        max_steps: 3,
        max_tokens: 1_000_000,
    };
    let out = run(
        &client(&server),
        &fs,
        None,
        inp,
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(
        (out.status, out.limit_reason.as_deref(), out.steps),
        (RunEndStatus::Limit, Some("steps"), 3)
    );
    // Every tool call was answered, so the history can continue.
    assert_eq!(log.finished().len(), 3);

    let mut inp = input("loop forever", true, vec![]);
    inp.limits = RunLimits {
        max_steps: 24,
        max_tokens: 50,
    };
    let out = run(
        &client(&server),
        &fs,
        None,
        inp,
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(
        (out.status, out.limit_reason.as_deref()),
        (RunEndStatus::Limit, Some("tokens"))
    );
    assert!(out.steps < 5 && out.prompt_tokens + out.completion_tokens >= 50);
}

fn seed(dir: &std::path::Path) {
    std::fs::write(dir.join("index.html"), mockllm::agent::INDEX_HTML).unwrap();
    std::fs::write(dir.join("styles.css"), mockllm::agent::STYLES_CSS).unwrap();
}

fn editor(prompt: &str) -> RunInput {
    RunInput {
        scope: Some(Scope {
            max_files: 2,
            max_lines: 120,
        }),
        ..input(prompt, true, vec![])
    }
}

#[tokio::test]
async fn editor_makes_a_scoped_edit() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let fs = FolderFs::new(dir.path());
    let mut log = Log::default();
    let out = run(
        &client(&server),
        &fs,
        None,
        editor("Make the title shorter"),
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done, "{out:?}");
    assert_eq!(out.written, vec!["index.html"]);
    let html = std::fs::read_to_string(dir.path().join("index.html")).unwrap();
    assert!(html.contains(">Roasted on Tuesdays.</h1>"));
    // The Editor is offered request_escalation; a lead run isn't.
    let reqs = server.state.requests();
    let tools = |i: usize| reqs[i].body["tools"].to_string();
    assert!(tools(0).contains("request_escalation"));
}

#[tokio::test]
async fn scope_guard_stops_an_overreaching_editor() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let fs = FolderFs::new(dir.path());
    let mut log = Log::default();
    let out = run(
        &client(&server),
        &fs,
        None,
        editor("Make this card match the hero [overreach]"),
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Escalated, "{out:?}");
    assert!(
        out.escalation.as_deref().unwrap().contains("150 lines"),
        "{out:?}"
    );
    assert!(out.written.is_empty(), "the write never ran");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("styles.css")).unwrap(),
        mockllm::agent::STYLES_CSS
    );
    let r = log.finished();
    assert_eq!(r.len(), 1);
    assert!(!r[0].ok && r[0].summary.contains("beyond the Editor's scope"));

    // Without a scope (the Design lead), the same write goes through.
    let out = run(
        &client(&server),
        &fs,
        None,
        input("Make this card match the hero [overreach]", true, vec![]),
        &CancellationToken::new(),
        &mut Log::default(),
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done, "{out:?}");
}

#[tokio::test]
async fn editor_can_ask_for_the_lead() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let mut log = Log::default();
    let out = run(
        &client(&server),
        &FolderFs::new(dir.path()),
        None,
        editor("Add a pricing section [escalate]"),
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Escalated);
    assert_eq!(
        out.escalation.as_deref(),
        Some("This needs a new section and layout changes across the page.")
    );
    assert!(log.finished()[0].ok);
}

#[tokio::test]
async fn plan_phase_is_read_only_and_vision_gets_no_tools() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let fs = FolderFs::new(dir.path());
    let out = run(
        &client(&server),
        &fs,
        None,
        RunInput {
            tool_set: ToolSet::ReadOnly,
            ..input("Add a Journal link to the nav", true, vec![])
        },
        &CancellationToken::new(),
        &mut Log::default(),
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done);
    assert!(out.written.is_empty() && out.final_text.starts_with("1. In `index.html`"));
    let reqs = server.state.requests();
    let t = reqs[0].body["tools"].to_string();
    assert!(t.contains("read_file") && !t.contains("write_file") && !t.contains("edit_file"));

    let image = Message {
        role: Role::User,
        content: Some(kiln_providers::Content::Parts(vec![
            kiln_providers::Part::Text {
                text: "Describe this".into(),
            },
            kiln_providers::Part::ImageUrl {
                image_url: kiln_providers::ImageUrl {
                    url: "data:image/png;base64,iVBORw0KGgo=".into(),
                    detail: None,
                },
            },
        ])),
        tool_calls: vec![],
        tool_call_id: None,
        reasoning_items: vec![],
    };
    let out = run(
        &client(&server),
        &fs,
        None,
        RunInput {
            tool_set: ToolSet::None,
            prompt: image,
            ..input("", true, vec![])
        },
        &CancellationToken::new(),
        &mut Log::default(),
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done);
    assert!(out.final_text.contains("pricing table"));
    assert!(
        server
            .state
            .requests()
            .last()
            .unwrap()
            .body
            .get("tools")
            .is_none()
    );
}

fn guarded(ask: bool) -> RunInput {
    RunInput {
        keep: Some(KeepGuard {
            edits: vec![KeptEdit {
                path: "index.html".into(),
                snippet: "Small-batch coffee, roasted on Tuesdays.".into(),
                what: "text of h1.title".into(),
            }],
            ask,
        }),
        ..editor("Make the title shorter")
    }
}

#[tokio::test]
async fn asks_before_changing_a_manual_edit() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let fs = FolderFs::new(dir.path());
    let mut log = Log::default();
    let out = run(
        &client(&server),
        &fs,
        None,
        guarded(true),
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::ManualEdits, "{out:?}");
    assert_eq!(out.overwrite, ["text of h1.title"]);
    assert!(out.written.is_empty());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("index.html")).unwrap(),
        mockllm::agent::INDEX_HTML
    );
    let last = log.finished().last().cloned().unwrap();
    assert_eq!((last.name.as_str(), last.ok), ("edit_file", false));
}

#[tokio::test]
async fn keeps_a_manual_edit_the_user_chose_to_keep() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let fs = FolderFs::new(dir.path());
    let mut log = Log::default();
    let out = run(
        &client(&server),
        &fs,
        None,
        guarded(false),
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done, "{out:?}");
    assert!(out.written.is_empty());
    let refused = log
        .finished()
        .into_iter()
        .find(|r| r.name == "edit_file")
        .unwrap();
    assert!(
        !refused.ok
            && refused
                .summary
                .contains("Kept your edit of text of h1.title")
    );
    assert!(refused.content.contains("chose to keep them"));
}

#[tokio::test]
async fn reports_on_the_comments_it_was_sent() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let fs = FolderFs::new(dir.path());
    let mut log = Log::default();
    let out = run(
        &client(&server),
        &fs,
        None,
        RunInput {
            comments: true,
            ..editor("Address these comments.\n\n## Comments\n### Comment 2\nShorter title\n### Comment 5\nAdd a photo [cannot]")
        },
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done, "{out:?}");
    assert_eq!(out.written, ["index.html"]);
    assert_eq!(
        out.comment_reports,
        [
            CommentReport {
                n: 2,
                resolved: true,
                note: None
            },
            CommentReport {
                n: 5,
                resolved: false,
                note: Some("That needs a photo the project doesn't have.".into())
            }
        ]
    );
    let last = log.finished().last().cloned().unwrap();
    assert_eq!(
        (last.name.as_str(), last.summary.as_str()),
        ("report_comments", "Resolved 1 of 2 comments")
    );
    // The tool was offered.
    let body = &server.state.requests()[0].body;
    assert!(
        body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["function"]["name"] == "report_comments")
    );
}

#[tokio::test]
async fn motion_request_writes_the_spec_and_generated_code() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    seed(dir.path());
    let fs = FolderFs::new(dir.path());
    let mut log = Log::default();
    let out = run(
        &client(&server),
        &fs,
        None,
        input("Stagger the feature cards in on scroll", true, vec![]),
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done, "{out:?}");
    assert_eq!(
        out.written,
        ["motion.json", "motion.css", "motion.js", "index.html"]
    );
    let names: Vec<(String, String)> = log
        .finished()
        .iter()
        .map(|r| (r.name.clone(), r.summary.clone()))
        .collect();
    assert_eq!(
        names,
        [
            (
                "read_motion".into(),
                "Read motion.json · no animations yet".into()
            ),
            ("write_motion".into(), "Wrote motion.json · 1 track".into())
        ]
    );
    let read = |f: &str| std::fs::read_to_string(dir.path().join(f)).unwrap();
    assert!(
        read("motion.css").contains(".features.km-in > .card { animation: km-bean-cards 500ms")
    );
    assert!(read("motion.js").contains("kmInView(\".features\", 0.2, true);"));
    assert!(read("index.html").contains("<script src=\"motion.js\" defer></script>"));
    // write_file can't touch the generated code.
    let refused = kiln_agent::tools::run_tool(
        &fs,
        None,
        "write_file",
        r#"{"path":"motion.css","content":"/* mine */"}"#,
    );
    assert!(!refused.ok && refused.result.contains("write_motion"));
}

#[tokio::test]
async fn reasoning_model_moves_to_responses_and_keeps_its_reasoning() {
    let server = MockServer::start(0).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let fs = FolderFs::new(dir.path());
    let ds = design();
    let mut log = Log::default();
    let out = run(
        &client(&server),
        &fs,
        Some(&ds),
        RunInput {
            model: "mock-agent-luna".into(),
            api_fallback: true,
            ..input("A landing page for a coffee roaster", true, vec![])
        },
        &CancellationToken::new(),
        &mut log,
    )
    .await;
    assert_eq!(out.status, RunEndStatus::Done, "{out:?}");
    assert_eq!(out.written, vec!["index.html", "styles.css"]);
    let reqs = server.state.requests();
    // One refused Chat Completions call, then every step on /responses.
    assert_eq!(reqs[0].path, "/v1/chat/completions");
    assert!(reqs[1..].iter().all(|r| r.path == "/v1/responses"));
    assert_eq!(reqs.len(), 5);
    // Each later step sends back the reasoning item of every earlier step.
    let last = &reqs.last().unwrap().body["input"];
    let reasoning = last
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["type"] == "reasoning")
        .count();
    assert_eq!(reasoning, 3);
}
