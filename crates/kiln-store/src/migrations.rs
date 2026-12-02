//! Schema migrations. Append new `M::up` entries; never edit a shipped one.

use rusqlite_migration::{M, Migrations};

pub(crate) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(V1), M::up(V2)])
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
