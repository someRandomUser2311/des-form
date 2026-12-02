# Kiln

A local-first desktop app for AI-assisted design, built with Tauri 2, Svelte 5 and Rust. Inspired by [nexu-io/open-design](https://github.com/nexu-io/open-design) (Apache-2.0).

- `requirements.md`: the spec.
- `design/`: clickable HTML previews of every screen (the visual spec). Serve with `python3 -m http.server 4173 --directory design`.

## Develop

Requirements: macOS, Rust (stable), Node 24+, Xcode Command Line Tools.

```bash
npm install
npm run tauri dev      # run the app
npm run check          # svelte-check, eslint, vitest, rustfmt, clippy, cargo test
npm run tauri build -- --bundles dmg   # unsigned DMG in target/release/bundle/dmg
```

`cargo test` regenerates the typed IPC bindings in `src/lib/ipc/bindings.ts`.

### Preview spike (M1)

```bash
KILN_DEV_OPEN=$PWD/tests/fixtures/spike-site npm run tauri dev
```

Opens `/dev/preview` on a folder: hover shows `tag.class W×H · file:line`, double-click edits plain text in place (only that byte range of the file changes), Select/Interact switches whether clicks reach the page, and the spike probes report in the Events panel. Edits write to the folder, so point it at a copy if you want to keep the fixture clean.

### Providers (M2)

Kiln talks to OpenAI-compatible endpoints (LiteLLM, vLLM, OpenAI…) and Azure OpenAI (API key, Chat Completions) only. API keys and secret headers go to the macOS Keychain (service `com.kiln.app`); the database keeps only the last 4 characters as a hint. Every model call, including connection tests, writes a row to the Usage page (tokens, TTFT, latency, retries). Prompt and reply text are never logged.

`tools/mockllm` is a fake OpenAI/Azure server for tests and offline work (key `sk-mock` or `azure-mock`; models `mock-gpt`, `mock-slow`, `mock-429`, `mock-nousage`, `mock-novision`, …):

```bash
cargo run -p mockllm -- --port 4320
KILN_DEV_SELFTEST=http://127.0.0.1:4320 KILN_DEV_SECRETS=memory npm run tauri dev   # runs /dev/selftest, logs "SELFTEST PASS"
```

Debug-build-only environment variables (release builds ignore them):

| Variable | Effect |
|---|---|
| `KILN_DATA_DIR` | Use this folder for `kiln.db` and logs instead of Application Support |
| `KILN_DEV_SECRETS=memory` | Keep secrets in memory instead of the Keychain (avoids Keychain prompts after each rebuild) |
| `KILN_DEV_SELFTEST=<url>` | Open `/dev/selftest` and run the provider self-test against mockllm at `<url>` |
| `KILN_DEV_OPEN=<folder>` | Open `/dev/preview` on a folder |

`/dev/chat` is a scratch chat for trying a model, with Stop.

### Browser and e2e testing

The preview also runs in a normal browser through `tools/preview-devserver` (same Rust code as the app's `kiln-preview://` scheme, HTTP on 127.0.0.1:4310):

```bash
cargo run -p preview-devserver -- tests/fixtures/spike-site   # then open http://localhost:1420/dev/preview
npm run e2e                                                    # Playwright, WebKit + Chromium
```

First run of the e2e suite needs `npx playwright install webkit chromium`. The provider, onboarding and chat suites run against a fake in-page Tauri backend (`tests/e2e/fake-backend.ts`); set `KILN_SHOTS=<dir>` to save WebKit screenshots.

## Layout

- `src/`: SvelteKit SPA (Svelte 5 runes). Shared code lives in `src/lib` and is imported as `#lib/…`.
- `src-tauri/`: thin Tauri glue (commands, protocol, native calls).
- `crates/kiln-*`: the core logic, testable without Tauri.
- `tools/`: dev-only binaries (`preview-devserver`, `mockllm`).
- `tests/e2e`, `tests/fixtures`: Playwright suites and fixture projects.

## Installing the DMG

The DMG is not notarized. After dragging Kiln to Applications, right-click it and choose **Open** the first time.
