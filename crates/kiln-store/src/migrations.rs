//! Schema migrations. Append new `M::up` entries; never edit a shipped one.

use rusqlite_migration::{M, Migrations};

pub(crate) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(V1)])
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
