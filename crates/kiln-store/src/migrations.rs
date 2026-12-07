//! Schema migrations. Append new `M::up` entries; never edit a shipped one.

use rusqlite_migration::{M, Migrations};

pub(crate) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(V1),
        M::up(V2),
        M::up(V3),
        M::up(V4),
        M::up(V5),
        M::up(V6),
        M::up(V7),
        M::up(V8),
        M::up(V9),
        M::up(V10),
    ])
}

/// v1 (M2): settings, providers, models, usage log.
const V1: &str = r#"
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL              -- JSON
);

CREATE TABLE providers (
    id                    TEXT PRIMARY KEY,
    kind                  TEXT NOT NULL CHECK (kind IN ('openai', 'azure')),
    name                  TEXT NOT NULL,
    base_url              TEXT NOT NULL,   -- OpenAI-compatible base (…/v1) or Azure resource endpoint
    azure_api_version     TEXT,
    azure_v1_route        INTEGER NOT NULL DEFAULT 0,
    headers               TEXT NOT NULL DEFAULT '[]', -- JSON [{name, secret, value?}]; secret values live in the keychain
    allow_private_network INTEGER NOT NULL DEFAULT 0,
    key_hint              TEXT,            -- last 4 characters of the key, for display
    last_test_at          INTEGER,
    last_test_ok          INTEGER,
    last_test_ms          INTEGER,
    last_test_error       TEXT,
    created_at            INTEGER NOT NULL,
    updated_at            INTEGER NOT NULL
);

CREATE TABLE models (
    id                 TEXT PRIMARY KEY,
    provider_id        TEXT NOT NULL REFERENCES providers (id) ON DELETE CASCADE,
    name               TEXT NOT NULL,      -- model id, or Azure deployment name
    source             TEXT NOT NULL CHECK (source IN ('discovered', 'manual', 'deployment')),
    tools_detected     INTEGER,
    vision_detected    INTEGER,
    stream_usage       INTEGER,            -- provider reports usage when streaming
    tools_override     INTEGER,
    vision_override    INTEGER,
    context_window     INTEGER,
    max_output         INTEGER,
    token_param        TEXT NOT NULL DEFAULT 'max_tokens' CHECK (token_param IN ('max_tokens', 'max_completion_tokens')),
    price_in           REAL,               -- USD per 1M tokens
    price_out          REAL,
    price_cached       REAL,
    last_tested_at     INTEGER,
    created_at         INTEGER NOT NULL,
    UNIQUE (provider_id, name)
);

CREATE TABLE usage_log (
    id                INTEGER PRIMARY KEY,
    at                INTEGER NOT NULL,    -- unix ms, request start
    project_id        TEXT,
    chat_id           TEXT,
    message_id        TEXT,
    run_id            TEXT,
    role              TEXT,                -- model role (lead, editor, vision, motion, utility)
    purpose           TEXT NOT NULL,       -- chat, test, title, compact, …
    provider_id       TEXT,
    provider_name     TEXT NOT NULL,
    model             TEXT NOT NULL,
    prompt_tokens     INTEGER,
    completion_tokens INTEGER,
    cached_tokens     INTEGER,
    reasoning_tokens  INTEGER,
    estimated         INTEGER NOT NULL DEFAULT 0,
    ttft_ms           INTEGER,
    latency_ms        INTEGER NOT NULL,
    status            TEXT NOT NULL CHECK (status IN ('ok', 'error', 'cancelled')),
    http_status       INTEGER,
    error_code        TEXT,
    retries           INTEGER NOT NULL DEFAULT 0,
    cost_usd          REAL
);
CREATE INDEX usage_log_at ON usage_log (at);
CREATE INDEX usage_log_chat ON usage_log (chat_id, at);
CREATE INDEX usage_log_project ON usage_log (project_id, at);
"#;

/// v2 (M3): projects, chats, revisions. File contents live in the blob store
/// (app data `blobs/`); a revision lists every file of the project at that point.
const V2: &str = r#"
CREATE TABLE projects (
    id               TEXT PRIMARY KEY,
    name             TEXT NOT NULL,
    kind             TEXT NOT NULL CHECK (kind IN ('prototype', 'landing', 'dashboard', 'deck', 'mobile')),
    design_system_id TEXT,
    model_id         TEXT,
    root             TEXT NOT NULL,          -- absolute path of the project folder
    entry            TEXT NOT NULL DEFAULT 'index.html',
    brief            TEXT,
    head_revision_id TEXT,                   -- current revision (undo/redo move it)
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,       -- last edit
    opened_at        INTEGER,
    trashed_at       INTEGER                 -- moved to the system Trash; restorable by re-importing
);
CREATE INDEX projects_updated ON projects (updated_at);

CREATE TABLE chats (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    title      TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX chats_project ON chats (project_id, updated_at);

CREATE TABLE revisions (
    id            TEXT PRIMARY KEY,
    project_id    TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    parent_id     TEXT REFERENCES revisions (id),
    seq           INTEGER NOT NULL,          -- 1, 2, 3… per project
    source        TEXT NOT NULL CHECK (source IN ('create', 'import', 'manual', 'code', 'agent', 'external', 'restore')),
    label         TEXT NOT NULL,
    checkpoint    TEXT,                      -- name, for named checkpoints
    run_id        TEXT,
    files_added   INTEGER NOT NULL DEFAULT 0,
    files_changed INTEGER NOT NULL DEFAULT 0,
    files_removed INTEGER NOT NULL DEFAULT 0,
    paths         TEXT NOT NULL DEFAULT '[]', -- JSON: changed paths (first 50)
    created_at    INTEGER NOT NULL,
    UNIQUE (project_id, seq)
);
CREATE INDEX revisions_parent ON revisions (parent_id);

CREATE TABLE revision_files (
    revision_id TEXT NOT NULL REFERENCES revisions (id) ON DELETE CASCADE,
    path        TEXT NOT NULL,               -- relative, '/'-separated
    hash        TEXT NOT NULL,               -- BLAKE3 hex of the content
    size        INTEGER NOT NULL,
    PRIMARY KEY (revision_id, path)
) WITHOUT ROWID;
"#;

/// v3 (M4): agent runs, the chat transcript and tool calls.
const V3: &str = r#"
CREATE TABLE runs (
    id               TEXT PRIMARY KEY,
    project_id       TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    chat_id          TEXT NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
    status           TEXT NOT NULL CHECK (status IN ('running', 'done', 'error', 'cancelled', 'limit')),
    model_id         TEXT,
    model_name       TEXT NOT NULL,
    provider_name    TEXT NOT NULL,
    steps            INTEGER NOT NULL DEFAULT 0,
    prompt_tokens    INTEGER NOT NULL DEFAULT 0,
    completion_tokens INTEGER NOT NULL DEFAULT 0,
    base_revision_id TEXT,                   -- HEAD before the run (undo run goes back here)
    revision_id      TEXT,                   -- the run's revision, if it changed files
    error            TEXT,
    limit_reason     TEXT,                   -- 'steps' or 'tokens'
    started_at       INTEGER NOT NULL,
    ended_at         INTEGER
);
CREATE INDEX runs_chat ON runs (chat_id, started_at);

CREATE TABLE messages (
    id           TEXT PRIMARY KEY,
    chat_id      TEXT NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
    run_id       TEXT,
    seq          INTEGER NOT NULL,
    role         TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'tool')),
    text         TEXT NOT NULL DEFAULT '',
    reasoning    TEXT NOT NULL DEFAULT '',
    tool_calls   TEXT NOT NULL DEFAULT '[]', -- JSON, assistant messages: the model's tool calls
    tool_call_id TEXT,                       -- tool messages: which call this answers
    notice       TEXT,                       -- e.g. "Retried after a 429"
    model        TEXT,
    created_at   INTEGER NOT NULL,
    UNIQUE (chat_id, seq)
);

CREATE TABLE tool_calls (
    id          TEXT PRIMARY KEY,            -- run id + the model's call id
    run_id      TEXT NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
    message_id  TEXT NOT NULL,
    call_id     TEXT NOT NULL,
    name        TEXT NOT NULL,
    args        TEXT NOT NULL,               -- JSON text as the model sent it (file contents trimmed)
    status      TEXT NOT NULL CHECK (status IN ('running', 'ok', 'error')),
    summary     TEXT NOT NULL DEFAULT '',
    path        TEXT,
    added       INTEGER NOT NULL DEFAULT 0,
    removed     INTEGER NOT NULL DEFAULT 0,
    ms          INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL
);
CREATE INDEX tool_calls_run ON tool_calls (run_id, created_at);
"#;

/// v4 (M5): model roles. Which model each role uses (app-wide or per project),
/// and the role that did each run and message.
const V4: &str = r#"
CREATE TABLE role_assignments (
    scope    TEXT NOT NULL,                  -- 'app' or a project id
    role     TEXT NOT NULL CHECK (role IN ('lead', 'editor', 'vision', 'motion', 'utility')),
    model_id TEXT NOT NULL,
    PRIMARY KEY (scope, role)
) WITHOUT ROWID;

ALTER TABLE runs ADD COLUMN role TEXT NOT NULL DEFAULT 'lead';
ALTER TABLE runs ADD COLUMN route_reason TEXT;      -- why Auto picked the role, or "pinned"
ALTER TABLE runs ADD COLUMN escalation TEXT;        -- why the Editor stopped and asked for the Design lead

ALTER TABLE messages ADD COLUMN agent_role TEXT;    -- assistant messages: the role that wrote it
ALTER TABLE messages ADD COLUMN attachments TEXT NOT NULL DEFAULT '[]'; -- user messages: images (JSON)
"#;

/// v5 (M6): context compaction, and the provider's token ratio per chat.
const V5: &str = r#"
CREATE TABLE compactions (
    id            TEXT PRIMARY KEY,
    chat_id       TEXT NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
    summary       TEXT NOT NULL,               -- what's sent instead of the older messages
    tokens_before INTEGER NOT NULL,            -- context estimate before and after
    tokens_after  INTEGER NOT NULL,
    auto          INTEGER NOT NULL DEFAULT 0,  -- 1: the threshold was reached
    threshold     INTEGER,                     -- percent, for auto
    model         TEXT NOT NULL,               -- the Utility model that wrote the summary
    messages      INTEGER NOT NULL,            -- messages folded into the summary
    kept_turns    INTEGER NOT NULL,
    created_at    INTEGER NOT NULL,
    undone_at     INTEGER
);
CREATE INDEX compactions_chat ON compactions (chat_id, created_at);

ALTER TABLE messages ADD COLUMN compacted_by TEXT;  -- the compaction that replaced it (no longer sent)

ALTER TABLE chats ADD COLUMN token_family TEXT;     -- tokenizer family of the ratio below
ALTER TABLE chats ADD COLUMN token_ratio REAL;      -- provider-reported / estimated prompt tokens
"#;

/// v6 (M8): manual edits the agent asks about before changing, and the run
/// that stopped to ask.
const V6: &str = r#"
CREATE TABLE manual_edits (
    id         INTEGER PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    file       TEXT NOT NULL,
    snippet    TEXT NOT NULL,                   -- text the edit left in the file
    what       TEXT NOT NULL,                   -- "color of h1.title"
    created_at INTEGER NOT NULL
);
CREATE INDEX manual_edits_project ON manual_edits(project_id);

ALTER TABLE runs ADD COLUMN overwrite TEXT;      -- JSON: manual edits the run stopped before changing
"#;

/// v7 (M9): comments on elements for the agent.
const V7: &str = r#"
CREATE TABLE comments (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    n          INTEGER NOT NULL,                -- number on the pin, per project
    file       TEXT NOT NULL,                   -- the page it was left on
    body       TEXT NOT NULL,
    quote      TEXT,                            -- selected text it is about
    targets    TEXT NOT NULL,                   -- JSON: elements with anchors
    status     TEXT NOT NULL DEFAULT 'open',    -- open, sent, resolved, review, orphaned
    run_id     TEXT,                            -- the run it was last sent with
    note       TEXT,                            -- why it needs review
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (project_id, n)
);
"#;

/// v8 (M12): checkpoint notes (History) and time-pinned comments (Animate).
const V8: &str = r#"
ALTER TABLE revisions ADD COLUMN checkpoint_note TEXT;
ALTER TABLE comments ADD COLUMN motion TEXT;     -- JSON: scene, track and time it is pinned to
"#;

/// v9 (M13): the skill a project follows, and the design system a project drafts.
const V9: &str = r#"
ALTER TABLE projects ADD COLUMN skill_id TEXT;
ALTER TABLE projects ADD COLUMN ds_draft TEXT;   -- design system id this project drafts (create/edit with agent)
"#;

/// v10: which API each model uses (Chat Completions or Responses): the user's
/// choice, and what calls found.
const V10: &str = r#"
ALTER TABLE models ADD COLUMN api_override TEXT;   -- 'chat' | 'responses'; NULL = Auto
ALTER TABLE models ADD COLUMN api_detected TEXT;
"#;
