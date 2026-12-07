# Requirements — Open Design rebuild (Tauri 2 · Svelte 5 · Rust)

Status: **v0.5** · 2026-12-02 · Build plan approved; implementation in progress (milestone M0).

## 1. Overview

A local-first desktop app for AI-assisted design. The user writes a brief, picks a design system, and an AI agent produces a design: an HTML prototype, landing page, dashboard or slide deck. The user then refines it with chat, direct manual edits, and comments attached to specific elements in the preview.

It is inspired by [nexu-io/open-design](https://github.com/nexu-io/open-design) (Apache-2.0). It is a new codebase with a different stack and a narrower scope, not a port.

### 1.1 Goals
- **G1.** One desktop app that is small, fast and installable on macOS and Windows. Linux is best-effort.
- **G2.** Bring your own model through your own endpoints only: LiteLLM-style (OpenAI-compatible) and Azure.
- **G3.** Fine-grained iteration. Edit or comment on one specific element instead of regenerating the whole page.
- **G4.** Designs follow a chosen design system (`DESIGN.md` + tokens).
- **G5.** Everything is stored locally. Nothing leaves the machine except calls to the user's configured model endpoints.

### 1.2 Non-goals
- **NG1.** No launching of coding-agent CLIs (Claude Code, Codex, Cursor Agent, etc.). The app runs its own agent loop.
- **NG2.** No hosted cloud service, accounts or real-time multi-user collaboration.
- **NG3.** No video generation (HyperFrames-style motion graphics). Designing **UI animations** is in scope (§7); recording animations to video is a later phase.
- **NG4.** No MCP server or `od` CLI in the first releases (may come later, see §11).
- **NG5.** No analytics or telemetry by default.

## 2. Tech stack

| Layer | Choice |
|---|---|
| Desktop shell | Tauri 2 |
| Frontend | Svelte 5 (runes) + SvelteKit, static adapter (SPA), TypeScript |
| Backend | Rust (tokio). Exposed to the UI through Tauri commands and events |
| Storage | SQLite (`rusqlite` or `sqlx`) for metadata. Project files on disk |
| Secrets | One encrypted JSON file (`secrets.json`, XChaCha20-Poly1305, key built into the app, mode 0600) in app data or a user-chosen folder. Never in SQLite or in plain text (revised 2026-12-07; was the OS keychain) |
| HTTP / streaming | `reqwest` with SSE parsing |
| HTML processing | `lol_html` or `html5ever`, for source mapping in the preview |
| Code editor | CodeMirror 6 |

## 3. Model providers (BYOK)

**PR-1. Provider types**
- **OpenAI-compatible / LiteLLM**: base URL, API key, model name, optional extra headers. Calls `POST {base}/chat/completions` with streaming. This also covers vLLM, Ollama, LM Studio and similar servers.
- **Azure OpenAI**: resource endpoint, deployment name, API version (or the newer `/openai/v1/` route), and API key. Calls use the `api-key` header. API-key auth only; Entra ID (Azure AD) is not supported (decided 2026-12-01).

**PR-2.** The user can add, edit, test and delete any number of providers. Each provider has a display name.

**PR-3.** Each model entry declares its capabilities: tool calling, image input (vision), context window and max output tokens. The user can set these by hand. A "Test connection" button checks connectivity, streaming and tool calling.

**PR-4.** Which model does what is set through **model roles** (§3.1): app-wide defaults, per-project overrides and per-message overrides.

**PR-5.** Responses stream token by token. The user can cancel at any time. Network errors, rate limits (429) and auth errors (401/403) show clear messages and allow a retry.

**PR-6.** API keys live only in Kiln's encrypted secrets file on disk (revised 2026-12-07; was the OS keychain). Settings → Storage shows the file and can move it to another folder. They are never logged and never sent to the frontend after saving. Keys left in the keychain by earlier versions are moved into the file once.

**PR-7.** Fallback mode: if a model has no tool calling, the agent asks for one complete `<artifact>` block per reply and the app parses it.

**PR-1a.** Scope (decided 2026-12-02): Azure OpenAI only (no Azure AI Foundry / Anthropic Messages API). ~~Both provider types use the Chat Completions API only.~~ Revised 2026-12-07: each model is called through either the **Chat Completions** API or the **Responses** API (`/responses`; on Azure the v1 route or a 2025-03-01-preview or later api-version). Settings → Models has a per-model **API** choice: Auto, Chat Completions or Responses. Auto guesses Responses for OpenAI reasoning families (o-series, GPT-5 and later, Codex) and switches automatically when the provider says a request needs the other API; what it learns is saved on the model. Responses calls send `store: false` and pass the model's encrypted reasoning items back between the steps of one agent run; reasoning is never stored.

### 3.1 Model roles and routing

**MR-1. Roles.** Each kind of work is done by a role, and each role is assigned a model:

| Role | Does | Needs |
|---|---|---|
| **Design lead** | Thinking and major design: first drafts from a brief, new sections, layout changes, restyles across files, plans for large changes | Tool calling, large context |
| **Editor** | Small, scoped edits: selected elements, comment fixes, copy and style tweaks | Tool calling |
| **Vision** | Reads images: comment screenshots, reference images, visual self-checks of the rendered page | Image input |
| **Motion** | Designs UI animations (§7) | Tool calling. Defaults to "same as Design lead" |
| **Utility** | Chat titles, revision labels, summaries, context compaction (§4.1) | Anything cheap and fast |

**MR-2. App-wide defaults** are set in Settings → Model roles. Any role can be set to "same as Design lead".

**MR-3. Per-project overrides** are set in the project's settings and shown in the Studio.

**MR-4. Per-message override.** The composer's model menu offers:
- **Auto** (default): the app picks the role (MR-5).
- A specific role, or a specific model, for this message only.
- "Use for the rest of this chat".

**MR-5. Auto routing** uses simple, visible rules (thresholds editable in Settings):
- A new brief, a request touching many elements or several files, or words like "redesign" → **Design lead**.
- A request scoped to selected elements, or up to N comments (default 5) → **Editor**.
- Animate mode, or a request about motion → **Motion**.
- Images or screenshots attached and the acting model has no image input → **Vision** describes them first, and the acting model receives the description.
- If the Editor's change grows beyond its scope, the agent stops and offers **"Escalate to Design lead"** instead of continuing silently.

**MR-6. Plan, then apply** (optional, per project or per message): the Design lead writes a short plan, and the Editor carries it out step by step. This keeps the expensive model for thinking and the cheaper one for edits.

**MR-7.** Every assistant message shows the role and model that produced it, including sub-steps (e.g. "Vision · gpt-4o read 3 screenshots").

**MR-8.** Settings warn when a role's model lacks what the role needs (for example an Editor model without tool calling, or a Vision model without image input).

## 4. Agent

**AG-1.** The Rust backend runs a tool-calling loop. It sends messages, carries out the tool calls the model makes, feeds the results back, and repeats until the model is done or a step limit is reached.

**AG-2.** Tools available to the agent, all limited to the current project folder:
- `list_files`, `read_file`
- `write_file`
- `edit_file`: exact string replacement. The preferred way to make small changes.
- `edit_element`: replace the source of one element, using its element ID (see §6)
- `read_design_system`: returns the active `DESIGN.md` and tokens

**AG-3.** The system prompt is built from a base prompt, the active design system's `DESIGN.md`, the selected skill or template instructions, and design guidance docs (typography, color, accessibility and similar).

**AG-4.** Every file the agent writes or edits is recorded as a revision, so it can be undone (see §9).

**AG-5.** The chat shows each tool call (file name and a diff summary) along with the streamed text.

**AG-6.** Each run is capped by token and step limits that the user can change.

### 4.1 Context window and compaction

**CX-1.** The chat always shows how full the context is for the next request, as a percentage of the acting model's context window (e.g. "38% · 48k / 128k"). It turns amber at 70% and red at 90%.

**CX-2.** Clicking the meter shows a breakdown: system prompt and skills, design system, project files in context, chat history, attachments and screenshots, and space reserved for the reply.

**CX-3.** The percentage updates when the model changes (a different role or a pinned model may have a smaller window). Counts are estimated locally per model family, then corrected with the usage the provider reports.

**CX-4. Compact.** A "Compact" action asks the Utility model to summarize older messages into a structured summary: decisions made, current state of the design, open comments and the user's stated preferences. The last few turns stay word for word. The chat shows a divider such as "Context compacted · 96k → 9k tokens" with the summary expandable. Older messages stay visible (dimmed) but are no longer sent.

**CX-5.** Auto-compact when the context reaches a threshold (default 85%, adjustable, can be turned off). The chat notes when it happened.

**CX-6.** A compaction can be undone if the full history still fits.

**CX-7.** To keep context small, the agent reads files through tools when needed rather than receiving the whole project, and selected elements and comments send only their snippets.

### 4.2 Token usage logs

**TU-1.** Every model call is recorded in SQLite: time, project, chat, message, role, provider, model or deployment, prompt tokens, completion tokens, cached prompt tokens and reasoning tokens (when the provider reports them), time to first token, total latency, status or error code, retries, and estimated cost.

**TU-2.** Counts come from the provider's reported usage (streaming with `stream_options.include_usage`). When a provider doesn't report usage, local estimates are stored and labelled "est.".

**TU-3. Per chat:** the Studio shows this chat's totals, and a usage panel lists each request.

**TU-4. Per project and app-wide:** a Usage page with totals, usage by day, and breakdowns by model, role, project and chat. Filters for date range, project, chat, model and role. The request log can be exported as CSV.

**TU-5. Cost (optional).** The user can enter prices per model (input, output and cached input per 1M tokens). Without prices, only tokens are shown.

**TU-6. Budgets (optional).** A soft monthly or per-project limit that shows a warning when reached.

**TU-7.** Logs store numbers, not content: no prompt text, replies or keys. An optional "keep request bodies for debugging" setting is off by default and local only.

**TU-8.** Log retention is configurable (default 12 months).

## 5. Projects and content

**PJ-1.** Home screen: a brief box, a project-type picker (prototype, landing page, dashboard, slide deck), a design-system picker, and example prompts.

**PJ-2.** Projects list: recent projects with thumbnails. The user can open, rename, duplicate and delete projects.

**PJ-3.** Each project is a folder on disk containing HTML, CSS, JS and assets, plus a metadata row in SQLite: name, type, design system, model, and chat history.

**PJ-3a.** Projects are plain HTML, CSS and JavaScript only, with no frameworks (React, Vue, etc.) and no build step. Files are served to the preview exactly as written (decided 2026-12-01). The agent's instructions must enforce this.

**PJ-4.** Design systems: a library of folders, each holding `DESIGN.md` and optionally `tokens.css`, assets and a manifest. A browser shows each one's colors, type and components. The user can import a folder or create a design system with the agent.

**PJ-5.** Skills and templates: a library of Markdown instruction packs and starter templates, browsable and searchable, with a "Use" action.

**PJ-6.** Content from the original Open Design repo (design systems, skills, templates, guidance docs) may be bundled under Apache-2.0, with its license and notices kept.

## 6. Preview, element selection and manual editing (core feature)

### 6.1 Preview
**PV-1.** The project is rendered in a sandboxed iframe (`sandbox="allow-scripts"`, no `allow-same-origin`). It is served through a custom Tauri protocol with a strict content security policy.

**PV-1a. Preview asset modes.** Settings → Privacy & network offers two modes, which set the preview's content security policy:
- **Fully local** (default): the preview loads only the project's own files. Remote images, fonts and stylesheets are blocked.
- **Allow https images & fonts**: images, fonts and stylesheets may also load from `https:` URLs.

Remote scripts are blocked in both modes.

**PV-2.** The preview refreshes live as files change. Scroll position is kept where possible.

**PV-3.** Viewport presets (desktop, tablet, mobile) plus custom sizes. Zoom.

**PV-4.** The user can switch between Preview, Code (CodeMirror) and Split views.

### 6.2 Source mapping
**SM-1.** When serving HTML to the preview, the backend gives each element a stable ID (`data-od-id`) mapped to the element's location in the source file. These IDs are only added in the preview. They are never written to the project's files.

**SM-2.** Because projects are plain HTML (PJ-3a), almost every element maps directly to its source. For the rare element created at runtime by the project's own JavaScript (no static source), selection falls back to a CSS selector plus a snapshot of the element's HTML. The UI says when an element has no direct source mapping.

### 6.3 Selection
**SE-1.** Inspect mode: hovering highlights an element and shows its tag, class and size. Clicking selects it.

**SE-2.** Multi-select with Shift-click. Selecting the parent or child of the current element with a keyboard shortcut and a breadcrumb.

**SE-3.** The selection panel shows the element's HTML, key computed styles and its source location (file and line). From there the user can jump to the code view.

### 6.4 Manual edits
**ME-1.** Double-click text to edit it in place.

**ME-2.** A style panel for the selected element: text color and background, font family, size, weight and line height, margin and padding, border and radius, width and height. Where possible, values snap to the design system's tokens.

**ME-3.** Replace an image or link (`src`/`href`).

**ME-4.** Delete or duplicate an element. Reorder siblings (move up/down; drag-and-drop later).

**ME-5.** Manual edits change only that element's source. The app never rewrites the whole file from the live page, so the rest of the file's formatting is kept.

**ME-6.** Every manual edit can be undone and redone, and is recorded as a revision.

### 6.5 Element comments for the agent
**CM-1.** The user can attach a comment to one or more selected elements, or to a selected range of text.

**CM-2.** Comments show as numbered pins on the preview and as a list in a side panel.

**CM-3.** The user can send one comment, a chosen subset, or all open comments to the agent in a single request.

**CM-4.** Each comment sent to the agent carries:
- the comment text
- the file path and source line range
- the element's HTML, its parent chain and key computed styles
- the element ID
- a cropped screenshot of the element, when the model accepts images

**CM-5.** The agent is told to change only the commented elements unless the comment asks for more.

**CM-6.** After the agent replies, each comment is marked resolved, or flagged for review. A comment whose element no longer exists is marked orphaned.

**CM-7.** Comments are saved with the project and kept across sessions.

## 7. UI animation (major feature)

Designing UI motion is a first-class part of the Studio: entrance animations, scroll reveals, hover and press feedback, state changes (menus, modals, accordions) and looping details.

### 7.1 Animate mode
**AN-1.** The Studio has two modes, **Design** and **Animate**. Animate mode adds a timeline panel below the preview; the preview stays interactive.

**AN-2. Timeline.** One track per animated element, labelled with its selector and source line. Keyframes are shown as markers on a time ruler. Controls: play, pause, loop, restart, playback speed (0.25×–1×), scrub with the playhead, and zoom.

**AN-3. Triggers.** Each animation has a trigger: page load, scroll into view, hover, press/click, focus, state change (a class or attribute toggle, e.g. menu open), or looping. An element can have several animations with different triggers. The timeline shows one trigger "scene" at a time (e.g. "Page load", "Hover: .cta").

**AN-4. Properties.** Opacity, translate, scale, rotate, blur, color and background, clip-path reveals and shadow. Layout properties (width, height, top, left) are allowed but flagged as a performance risk.

**AN-5. Easing.** Presets (linear, ease-out, ease-in-out, emphasized, overshoot), a cubic-bezier curve editor with draggable handles, and springs (stiffness, damping, mass), which are converted to CSS `linear()` easing. The design system's motion tokens (durations, easings) are offered first.

**AN-6. Stagger.** Apply one animation to a group of siblings with a step delay and an order (first to last, last to first, from the center, random).

**AN-7. Presets.** Fade in, fade up, scale in, slide, mask reveal, stagger list, hover lift, button press, skeleton shimmer, toast, modal open/close, accordion, number count-up and marquee. One click applies a preset, which can then be tweaked.

**AN-8. Properties panel.** For the selected track: trigger, duration, delay, iterations, direction, fill mode, easing, and the values at each keyframe.

**AN-9. State preview.** Force `:hover`, `:active` and `:focus` on the selected element, and toggle state classes, to design those animations without using the mouse.

### 7.2 Output
**AN-10. Plain code.** Animations are written as plain CSS (`@keyframes`, `animation`, `transition`) in `motion.css`, plus a small vanilla `motion.js` for scroll triggers (IntersectionObserver) and sequences or state changes (Web Animations API). No build step.

**AN-11. Spec file.** The timeline is saved as a declarative `motion.json` in the project; `motion.css` and `motion.js` are generated from it and marked as generated. If the user hand-edits the generated code, those animations show as "custom code" and are read-only on the timeline.

**AN-12. Reduced motion.** Generated code always includes a `prefers-reduced-motion` fallback (opacity only, or no motion). The preview has a toggle to simulate reduced motion.

**AN-13. Performance hints.** Each track shows whether it animates only compositor-friendly properties (transform, opacity) or may cause jank. A warning appears when many elements animate on page load.

### 7.3 Agent and comments
**AN-14.** Chat requests like "stagger the feature cards in on scroll" go to the **Motion** role. The agent edits `motion.json` through dedicated tools (`read_motion`, `write_motion`), and the timeline updates live.

**AN-15.** Comments can be pinned to an element **at a point in time** ("at 0.4s the card overshoots too much"). These are sent to the agent with the track's spec and frames around that time.

**AN-16.** Animation changes are revisions like any other edit, and History can replay before and after.

## 8. Export

**EX-1.** HTML as a single file with CSS, JS and images inlined.

**EX-2.** ZIP of the project folder.

**EX-3.** PDF of the page or deck, rendered by the system webview's print function (one page per slide for decks). An optional "Chromium-accurate" mode uses Chrome or Edge through the DevTools protocol when one is installed. Chromium is never bundled.

**EX-4.** PNG screenshot of the page or the selection.

**EX-5.** PPTX for slide decks (later phase).

**EX-6.** Animations are part of the project's files, so HTML and ZIP exports include them. Recording an animation scene to MP4, WebM or GIF is a later phase (needs headless Chromium and ffmpeg).

## 9. History and versions

**HV-1.** A revision is recorded for every agent edit and every manual edit, with its source (agent or manual), timestamp and diff. Revisions are stored in the app's data folder as content-addressed blobs; the project folder only gains `.kiln/project.json`, which lets a moved folder be re-linked.

**HV-2.** A timeline view: preview any revision, restore it, or compare two revisions.

**HV-3.** The user can create named checkpoints.

## 10. Non-functional requirements

**NF-1 Platforms:** macOS (Apple Silicon and Intel) is built and tested first. Windows x64 follows (the code stays cross-platform). Linux (WebKitGTK) is best-effort.

**NF-2 Rendering differences:** the preview uses the system webview (Safari's engine on macOS, WebView2 on Windows, WebKitGTK on Linux). This must be documented. A Chromium-accurate export mode is optional.

**NF-3 Performance:** cold start under 2 s. Idle memory under 200 MB. Preview refresh under 300 ms after a file write.

**NF-4 Security:**
- Agent file access is limited to the project folder.
- The preview is sandboxed and cannot call the Tauri API.
- Model calls go only to configured endpoints. Requests to private network addresses are allowed only when the user enables it, since LiteLLM often runs locally.

**NF-5 Privacy:** no telemetry. All data is local.

**NF-6 Distribution:** an unsigned DMG installed by hand (drag to Applications). No auto-updater, notarization or Developer ID for now; the app is ad-hoc signed, so macOS asks for right-click → Open the first time. The internal identifier is `com.kiln.app`, which also names the app-data folder.

**NF-7 Accessibility:** the app is fully usable with the keyboard, focus is always visible, and text meets WCAG AA contrast.

## 11. Phases

| Phase | Scope |
|---|---|
| **P0 — Foundations** | Tauri + Svelte scaffold, SQLite, secret store, provider setup and testing (LiteLLM + Azure), streaming chat, usage logging of every call (TU-1, TU-2) |
| **P1 — MVP** | Agent loop and tools, projects, design-system picker, preview with live refresh, code view, revisions, HTML/ZIP export, model roles with Auto routing and per-message override, context meter, manual and auto compaction, per-chat usage |
| **P2 — Precision editing** | Source mapping, inspect and select, manual edits (text, styles, image/link, delete/duplicate/reorder), element comments sent to the agent |
| **P3 — Motion** | Animate mode, timeline, triggers, easing editor and springs, stagger, presets, state preview, reduced motion, Motion role, time-pinned comments |
| **P4 — Content, decks and insight** | Skills and templates library, slide decks, PDF/PNG export, design-system browser and import, Usage page with charts, costs, budgets and CSV export |
| **P5 — Later** | PPTX export, animation video export, image generation, MCP server / CLI, drag-and-drop layout, Linux packaging |

## 12. Decisions

| Date | Decision |
|---|---|
| 2026-12-01 | No coding-agent CLIs. The app runs its own agent loop (NG1, §4). |
| 2026-12-01 | Providers are BYOK only: LiteLLM-style (OpenAI-compatible) and Azure OpenAI (§3). |
| 2026-12-01 | Azure uses API-key auth only. No Entra ID (PR-1). |
| 2026-12-01 | Projects are plain HTML/CSS/JS only, with no frameworks or build step (PJ-3a). |
| 2026-12-01 | Element selection, manual edits and element comments are a core feature (§6). |
| 2026-12-02 | Azure OpenAI only; no Azure AI Foundry (PR-1a). |
| 2026-12-02 | ~~Chat Completions API only, for both LiteLLM-style and Azure; no Responses API (PR-1a).~~ Superseded 2026-12-07. |
| 2026-12-02 | UI/UX is settled first through static HTML previews in `design/` before any app code. |
| 2026-12-02 | Token usage is logged for every call and viewable per chat, per project and app-wide (§4.2). |
| 2026-12-02 | The chat shows context usage as a percentage, with manual and automatic compaction (§4.1). |
| 2026-12-02 | Model roles decide which model does what, with app defaults and per-project/per-message overrides (§3.1). |
| 2026-12-02 | UI animation design is a major feature with its own Animate mode (§7). |
| 2026-12-02 | Generated animations use plain CSS + the Web Animations API only; no animation library is copied into projects (AN-10). |
| 2026-12-02 | macOS first; Windows later (NF-1). |
| 2026-12-02 | Distribution is an unsigned, hand-installed DMG with no updater (NF-6). |
| 2026-12-02 | The preview has two asset modes: Fully local, and Allow https images & fonts (PV-1a). |
| 2026-12-02 | PDF/PNG export uses the native webview, plus optional Chrome/Edge when installed (EX-3). |
| 2026-12-02 | Revisions live in app data as content-addressed blobs, not in the project folder (HV-1). |
| 2026-12-04 | Bundled skills, templates, craft guides and design systems are original Kiln content with no brand names; nothing is copied from Open Design. Open Design folders can still be imported by the user (PJ-6, open question 2). |
| 2026-12-07 | No default model prices ship. Costs use only the prices the user enters per model, and unpriced models show no cost (TU-5, open question 6). |
| 2026-12-07 | Responses API support per model, with Auto detection and fallback; reverses the 2026-12-02 "Chat Completions only" decision (PR-1a). Reasoning models need it to call tools while reasoning. |
| 2026-12-07 | API keys are saved only on disk, in an encrypted JSON file with a key built into the app; no OS keychain. The file is in app data by default or a folder the user picks (PR-6). This avoids keychain prompts after every ad-hoc-signed build; the trade-off is that anyone with both the file and the app can decrypt it. |
| 2026-12-07 | The soft limit (TU-6) is a rolling 30-day limit, total or per project. It only warns and never blocks a request. |

## 13. Open questions

1. **LiteLLM extras:** any custom headers or virtual-key conventions to support beyond a base URL + key?
2. ~~**Bundled content:** which of the original design systems and skills should ship in the app?~~ Decided 2026-12-04: original content only; Open Design content can be imported.
3. **Comments with images:** is attaching a screenshot crop required, or only when the model supports vision?
4. **Sharing:** is any sharing needed (e.g. exporting a review bundle), or is the app single-user only?
5. **Animation video export:** needed early, or fine as a later phase?
6. ~~**Costs:** should the app ship with default prices for common models, or only use prices you enter?~~ Decided 2026-12-07: only prices you enter.
