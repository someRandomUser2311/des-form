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

### Projects (M3)

A project is a plain folder under `~/Documents/Kiln Projects/<slug>/` (change it with the `projects.dir` setting). Kiln adds only `.kiln/project.json`, which holds the project's id so a moved folder can be imported again and relinked. Home creates a project from a bundled template (prototype, landing page, dashboard, slide deck, mobile) styled by a design system (Editorial, Mono, Paper); Projects lists, renames, duplicates, imports and trashes them.

- **History:** every change is a revision: create, code-view saves (grouped after a 1.2 s pause), preview text edits, edits made outside Kiln (the folder is watched), undo/redo. Revisions are full manifests of content-addressed, zstd-compressed blobs in the app data folder, so undo/redo (⌘Z / ⇧⌘Z outside the editor) rewrite the files on disk. An edit after an undo starts a branch; redo follows the newest one.
- **Code view:** CodeMirror over the project's text files. Edits autosave 150 ms after you stop typing, guarded by the hash of the version they started from; if the file changed underneath, a banner offers the disk version or yours. CSS saves hot-swap the page's stylesheets (no reload, no lost scroll); other files reload the preview.
- **Viewport:** Desktop 1280 / Tablet 768 / Mobile 390, a custom width or Fill; zoom Fit, 50–125 % (⌘+ / ⌘− / ⌘0).
- **Export:** a single HTML file with stylesheets, CSS imports, scripts (ES modules too), images and fonts inlined as data URLs, or a ZIP of the folder (dot-files and `node_modules` left out).

The projects self-test drives the real Studio in the app: it creates a project, edits CSS in the code view and times the preview refresh, then exercises undo/redo, an HTML edit, both exports, rename, duplicate and Trash:

```bash
KILN_DATA_DIR=/tmp/kiln-data KILN_PROJECTS_DIR=/tmp/kiln-projects KILN_DEV_SECRETS=memory \
  KILN_DEV_SELFTEST=projects:/tmp/kiln-export npm run tauri dev   # logs "SELFTEST PASS"
```

### Agent (M4)

The Studio's chat runs the design agent on the project's model (the project's own choice, else the default model). The agent works through tools — `list_files`, `read_file`, `write_file`, `edit_file` (exact, unique replacements, with errors that point at the near miss) and `read_design_system` — sandboxed to the project folder (no `..`, absolute paths, hidden files, `.kiln` or `node_modules`). Models without tool support (`tools` off in Settings → Models) get the same job through `<artifact path="…">` blocks in their reply.

- **Runs:** at most 24 steps and 400k tokens; a run that hits a limit offers **Continue**. **Stop** cancels mid-stream: files already written stay, the half-streamed tool call never runs, and the saved conversation stays valid for the next message.
- **Chat:** replies render as Markdown; each tool call is a row with its file and +/− lines (click the file to open it in the code view); reasoning shows as a collapsible Thought; retries (429s, timeouts) show while they wait. The preview and code view refresh as each file is written. A brief typed on Home is sent when the Studio opens an empty chat.
- **History:** a run is one revision. **Undo** on a run is a plain undo when it's the latest change; otherwise only the files that run changed are put back, as a new revision.
- **Utility calls:** after a run, the default model names the chat (first message) and the revision ("Added Journal link"). Every call, including these, is in the usage log with its project, chat and run.
- Runs, messages and tool calls are stored in `kiln.db`; runs still marked running when Kiln quit are closed as interrupted at the next start.

`tools/mockllm` has a scripted `mock-agent` model for this: it builds a two-file page from a brief, adds a Journal link with `edit_file` when asked, slows down with `[slow]` in the message, answers with artifact blocks for `[artifact]`, and loops on "loop". The agent self-test drives the real Studio against it (build from a brief, an `edit_file` change, Stop mid-run, Undo, the Utility names, usage rows):

```bash
cargo run -p mockllm   # in another terminal
KILN_DATA_DIR=/tmp/kiln-data KILN_PROJECTS_DIR=/tmp/kiln-projects KILN_DEV_SECRETS=memory \
  KILN_DEV_SELFTEST=agent:http://127.0.0.1:4320 npm run tauri dev   # logs "SELFTEST PASS"
```

Debug-build-only environment variables (release builds ignore them):

| Variable | Effect |
|---|---|
| `KILN_DATA_DIR` | Use this folder for `kiln.db` and logs instead of Application Support |
| `KILN_PROJECTS_DIR` | Create projects in this folder instead of `~/Documents/Kiln Projects` |
| `KILN_DEV_SECRETS=memory` | Keep secrets in memory instead of the Keychain (avoids Keychain prompts after each rebuild) |
| `KILN_DEV_SELFTEST=<url>` | Open `/dev/selftest` and run the provider self-test against mockllm at `<url>` |
| `KILN_DEV_SELFTEST=projects:<dir>` | Run the projects self-test, writing its exports to `<dir>` |
| `KILN_DEV_SELFTEST=agent:<url>` | Run the agent self-test against mockllm at `<url>` |
| `KILN_DEV_OPEN=<folder>` | Open `/dev/preview` on a folder |

`/dev/chat` is a scratch chat for trying a model, with Stop.

### Browser and e2e testing

The preview also runs in a normal browser through `tools/preview-devserver` (same Rust code as the app's `kiln-preview://` scheme, HTTP on 127.0.0.1:4310):

```bash
cargo run -p preview-devserver -- tests/fixtures/spike-site   # then open http://localhost:1420/dev/preview
npm run e2e                                                    # Playwright, WebKit + Chromium
```

First run of the e2e suite needs `npx playwright install webkit chromium`. The provider, onboarding, chat and projects suites run against a fake in-page Tauri backend (`tests/e2e/fake-backend.ts`); set `KILN_SHOTS=<dir>` to save WebKit screenshots.

## Layout

- `src/`: SvelteKit SPA (Svelte 5 runes). Shared code lives in `src/lib` and is imported as `#lib/…`.
- `src-tauri/`: thin Tauri glue (commands, protocol, native calls).
- `crates/kiln-*`: the core logic, testable without Tauri.
- `tools/`: dev-only binaries (`preview-devserver`, `mockllm`).
- `tests/e2e`, `tests/fixtures`: Playwright suites and fixture projects.

## Installing the DMG

The DMG is not notarized. After dragging Kiln to Applications, right-click it and choose **Open** the first time.
