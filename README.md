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

Kiln talks to OpenAI-compatible endpoints (LiteLLM, vLLM, OpenAI…) and Azure OpenAI (API key) only. API keys and secret header values are saved in one encrypted file, `secrets.json`, in the app data folder (or a folder you pick in Settings → Storage → API keys). Each value is sealed with XChaCha20-Poly1305 under a key built into the app, bound to its account name, and the file is readable only by your user (mode 0600). The database keeps only the last 4 characters as a hint. A build can use its own key by setting `KILN_SECRETS_KEY` when compiling; files from builds with different keys can't be read by each other. This stops the file being read by eye or by a tool that searches for keys, but anyone who has both the file and the Kiln app can decrypt it, so keep the file out of synced or shared folders. Keys that earlier versions saved in the macOS Keychain are moved into the file at the first launch (macOS may ask to allow access once per key) and removed from the Keychain. Every model call, including connection tests, writes a row to the Usage page (tokens, TTFT, latency, retries). Prompt and reply text are never logged.

`tools/mockllm` is a fake OpenAI/Azure server for tests and offline work (key `sk-mock` or `azure-mock`; models `mock-gpt`, `mock-slow`, `mock-429`, `mock-nousage`, `mock-novision`, …):

**Chat Completions or Responses.** Each model has an **API** setting in Settings → Models (Edit):
- **Auto** (default) uses `/responses` for OpenAI reasoning families (o-series, `gpt-5` and later, Codex) and `/chat/completions` for everything else. If the provider answers that a request needs the other API (for example "use /v1/responses" when a reasoning model gets tools), Kiln retries once on the other one and remembers it for that model. The model's badge says which API it uses and why.
- **Chat Completions** or **Responses** fixes the choice; errors are then shown as they are.
- Responses calls send `store: false` (nothing is kept on the provider) and ask for `reasoning.encrypted_content`, which is passed back between the steps of one agent run so a reasoning model keeps its train of thought between tool calls. It is never written to disk. If a server rejects either field, Kiln drops it and retries.
- Azure: the v1 route uses `/openai/v1/responses`; the deployment route uses `/openai/responses` with the model in the body and api-version `2025-04-01-preview` (or yours, if it is a newer preview).
- Test connection shows which API each check used, and the tool check reports a switch.

The mock serves `/responses` too; `mock-luna` behaves like a reasoning model that refuses tools on Chat Completions and refuses a tool result sent without its reasoning item.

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

`tools/mockllm` has a scripted `mock-agent` model for this: it builds a two-file page from a brief, adds a Journal link with `edit_file` when asked, slows down with `[slow]` in the message, answers with artifact blocks for `[artifact]`, and loops on "loop". The agent self-test drives the real Studio against it (build from a brief, an `edit_file` change, Stop mid-run, Undo, the Utility names, usage rows, and the model roles below):

```bash
cargo run -p mockllm   # in another terminal
KILN_DATA_DIR=/tmp/kiln-data KILN_PROJECTS_DIR=/tmp/kiln-projects KILN_DEV_SECRETS=memory \
  KILN_DEV_SELFTEST=agent:http://127.0.0.1:4320 npm run tauri dev   # logs "SELFTEST PASS"
```

### Model roles (M5)

Five roles decide which model does what: **Design lead** (new briefs, page-wide changes), **Editor** (small scoped edits), **Vision** (reads images), **Motion** (animation) and **Utility** (chat and revision names). Settings → Model roles sets each role's model app-wide, with warnings when a model lacks tool calling or image input, or has a small context window for the lead. The Studio's model menu → **Model roles for this project…** overrides any role per project. A role without a model uses the Design lead's, and the lead falls back to the default model.

- **Auto routing:** in order, a pin, motion words → Motion, a chat's first message → Design lead, page-wide words ("redesign", "restyle", "from scratch"…) → Design lead, up to 5 selected elements or comments → Editor, otherwise Design lead. The composer shows where the message will go and why ("Auto → Editor · 1 selected element").
- **The model menu next to Send:** Auto, a role, or a specific model, for this message or (with "keep") for the rest of the chat; and **Plan with Design lead, apply with Editor**, where the lead writes a read-only numbered plan and the Editor carries it out.
- **Images:** paste, drop or attach screenshots (PNG/JPEG/WebP/GIF, up to 6, 8 MB each). If the acting model can't read images, the Vision model describes them first and that description is passed on; the chat shows it as a Vision sub-step.
- **Escalation:** the Editor can call `request_escalation`, and Kiln stops it before a write that goes past its scope (default 2 files or 120 changed lines, checked with a dry run). The reply then offers **Escalate to Design lead**, which re-sends the request to the lead.
- Every reply and sub-step carries a role chip and its model; runs, messages and usage rows record the role.

mockllm adds `mock-agent-mini` (an Editor that shortens the hero title, or overreaches with `[overreach]`, or escalates with `[escalate]`) and `mock-agent-vision`. The agent self-test also covers the M5 exit criteria: one selected element goes to the Editor, "redesign" to the Design lead, an image to a non-vision lead gets a Vision sub-step, an overreaching Editor is stopped with styles.css untouched and escalates, and plan-then-apply.

### Context and compaction (M6)

The chat header shows how much of the acting model's context window the next request will use. That is the model Auto, or your pin, picks for what's in the composer, so the meter changes when the route or model changes. It turns amber at 70% and red at 90%. Click it to see where the tokens go: system prompt and tools, the design system, files the agent read, chat history, attachments, and the space kept free for the reply.

- **Counts** are local tiktoken estimates (o200k or cl100k, with a factor for Claude, Gemini and Mistral). Once a provider reports real usage for this chat, they are corrected by the ratio between the reported and estimated counts. A model without a known window is assumed to have 128k, and the meter says so.
- **Compaction:** the Utility model folds older turns into a structured summary (decisions, current state, open comments, preferences). The last turns are kept word for word. Folded messages stay in the chat, dimmed, under a "Context compacted" divider that shows the summary and the before and after token counts. Click **Compact now** in the breakdown to compact by hand; it also runs automatically before a run once the next request would pass the threshold. **Undo compaction** restores the latest compaction's messages if they still fit.
- **Settings → Agent:** max steps and tokens per run, auto-compact on or off, the threshold (default 85%), and how many turns are kept word for word (default 4).
- **Usage for this chat** (the button next to the meter): tokens in, out and cached, requests (retried, failed, estimated), estimated cost, compactions, tokens by role, and every request with its status. The numbers come from the same usage log as the Usage page.

The agent self-test also covers the M6 exit criteria. It auto-compacts at a lowered threshold, undoes the compaction, compacts by hand, checks that the meter changes with the model, and checks that the chat's usage totals match the usage log.

### Inspect and select (M7)

In Select mode (V), click an element in the preview to select it. ⇧-click adds or removes elements. Selected elements go to the composer as chips, and the agent gets their ids for `edit_element`. The **Inspector** on the right (toggle with **I** or the panel button in the top bar) shows the selection:

- **Inspect:** the element's path (click a step to select it), `file:line–line` (click to open the code view at it), its text, its HTML as written in the file, and the computed styles that matter (layout, typography, fill and border, with colour swatches). **Ask the agent** puts the cursor in the composer.
- **Layers:** the page's element tree with source lines. Hover a row to outline the element, click to select it (⇧-click to add), and the tree opens to the selection.
- **Keys** (from the app or with focus in the preview): ↵ first child, ⇧↵ parent, ⇥ / ⇧⇥ next / previous sibling, Esc clears.
- **Code ↔ element:** the selected element's lines are marked in the code view, and clicking a line of the shown page selects the innermost element written there.
- **Runtime elements:** an element the page's own script created has no source line. It is marked "runtime" (dashed outline, amber chip), and the agent gets its CSS selector, a snapshot of its HTML and the nearest element with source, with a hint to change the script that creates it.

`tests/e2e/inspect.spec.ts` drives all of this on the spike site through preview-devserver, with a script-created toast as the runtime element.

### Manual edits (M8)

Every manual edit is a byte-range patch to the source. The rest of the file is left byte for byte as it was, and each edit is saved as its own revision, so ⌘Z / ⌘⇧Z undo and redo it.

- **Text:** double-click plain text in the preview (or press **T** with the element selected), type, then ↵ to save or Esc to cancel.
- **Style panel** (Inspector, for elements with a source line). It covers typography, colours, background, radius, border, size, and margin and padding per side.
  - Changes show in the preview as you type and are written on ↵ or when you leave the field.
  - With **Snap to tokens** on, a value within 2px of a token in `tokens.css` becomes `var(--token)`.
  - Values that are not tokens are flagged **raw**.
- **Where a style change goes:**
  - If the element's class rule is used only by that element, the change goes to the rule.
  - If several elements use the rule, Kiln asks first: **All N** changes the rule, **Only this one** writes it to the element's `style` attribute.
  - You can set where changes go for the selected element under "Write style changes to".
- **Link and image:** edit `href`, `src` and `alt` in place. Project pages and images are offered as suggestions.
- **Structure:** duplicate (⌘D), move up or down (⌥↑ / ⌥↓) and delete (⌫). These work only on elements with a clear start and end in the source; an element missing its end tag can't be moved.
- **Ask before overwriting manual edits** (Settings → Agent, on by default):
  - If the agent wants to change text, a style or an attribute you edited by hand, the run stops and the chat asks **Let it change them** or **Keep my edits**.
  - With "Keep", the agent's writes that would undo your edit are refused.
  - Kept edits are stored per project. One stops being guarded once its text is no longer in the file.

`tests/e2e/edit.spec.ts` makes each kind of edit on a copy of the spike site and checks the exact bytes that changed on disk.

### Comments (M9)

Notes you leave on the page for the agent. Comments live in the app database with the project and survive reloads and restarts.

- **Leave a comment:** press **C** (or use the Comment tool), then click an element, or select some of its text first to quote it. In the Inspector, **Comment** works on the selected element and **Comment on all** on several. Write the note, then **Save** (⌘↵) or **Save & add to chat** (⇧⌘↵).
- **Pins and the list:** open comments show as numbered pins on the preview. The Inspector's **Comments** tab lists them with filters (Open, Sent, Resolved, All).
- **Sending:** check some comments and press **Send to agent**. With none checked, every open comment is sent. **Add to chat** attaches them to your next message instead. Each comment goes with:
  - its note and any quote;
  - the file and line range;
  - the element's HTML, its parent chain and key computed styles;
  - a crop of the element, taken with a native WKWebView snapshot. The crop is attached only when the acting model reads images and "Attach element screenshots" is on.
- **Routing:** a few comments go to the Editor, even on a chat's first message.
- **After the run:** the agent answers with `report_comments`.
  - Comments it fixed are **resolved**, and their pins go away.
  - Comments it couldn't fix, or didn't report on, are flagged **Needs review** with its note.
  - Cancelled or failed runs put comments back to open.
- **Following elements:** comments store an anchor rather than an element id (`kiln-sourcemap::anchor`). The anchor holds the element's tag, classes, id, text, parents and position, so a pin follows its element through edits. When the element is deleted, the comment becomes **Element removed** (orphaned). It reopens if the element comes back.

`tests/e2e/comments.spec.ts` covers pins, quotes, sending three comments, following an element through a duplicate, and orphaning on delete. It runs the real anchoring Rust code through preview-devserver (`/api/anchor`, `/api/locate`).

### Motion engine (M10)

Animations live in `motion.json` (format v1, `crates/kiln-motion`). Kiln compiles it into plain `motion.css` and `motion.js`, which use CSS animations and transitions, IntersectionObserver and the Web Animations API, with no library. It also links both files from every page.

- **Scenes and triggers:** load, scroll into view, hover, press, focus, state (a class on a target) and loop. Each scene holds tracks: a selector, an optional stagger of its children (first, last, center or random order), delay, duration, iterations, direction, fill, easing and keyframes. Keyframe values are opacity, x/y, scale, rotate, blur, clip, shadow, colours, and width/height (flagged as layout-heavy).
- **Easing:** presets, `cubicBezier`, or a `spring`. A spring is simulated and sampled into CSS `linear()`, with a cubic-bezier fallback for browsers that lack it.
- **Reduced motion:** every track gets a `prefers-reduced-motion` version. By default that is a short opacity fade; it can also be no animation, or the full animation kept.
- **Generated blocks:** each track's code sits in a `/* kiln:begin track:<id> <hash> */` block. If you edit a block by hand, it no longer matches its hash, so Kiln keeps it as **custom code** and stops regenerating it. Code outside the blocks is kept as well.
- **Agent:** "Stagger the feature cards in on scroll" goes to the Motion role, which calls `read_motion` and then `write_motion` with the whole spec. Kiln validates it, and invalid specs come back with exact errors. `write_file` on `motion.json` goes through the same path. The generated files are refused to `write_file` and `edit_file`. Models without tools get the format in their prompt and write `motion.json` as an artifact.
- **Code view:** the three motion files open read-only until you choose **Edit anyway**. Saving `motion.json` regenerates the code; so does editing it outside Kiln. Motion changes are revisions like any other edit.
- **Playback plan and performance:** `playback_plan()` and `perf()` expose what the Animate timeline (M11) will scrub. Each track is rated compositor-only, paint or layout, with warnings for heavy page-load motion.

`tests/e2e/motion.spec.ts` covers the M10 exit criterion. It applies the Motion agent's stagger spec through preview-devserver (`/api/motion`, `/api/export-html`) and exports the page as one HTML file. It then checks in WebKit and Chromium that the cards wait below the fold and start 80 ms apart, and that they fade only when reduced motion is on.

### Animate mode (M11)

The **Design / Animate** switch in the Studio top bar opens the timeline. It edits `motion.json` and nothing else. Each edit changes the spec in memory, so the preview follows at once. It is then saved with `motion_write`, which validates the spec, writes `motion.json`, regenerates `motion.css` and `motion.js`, and records a revision.

- **Timeline preview:** in Animate mode the canvas loads `/p/<id>/~t/<path>`. That route serves `motion.css` and `motion.js` as empty files, so the page's own motion code can't run. The bridge plays the playback plan instead, as paused Web Animations: `motionLoad` builds them, `motionSeek` scrubs them and `motionClear` removes them. `motionFocus` draws a box around a track's elements, and clicking an element in the preview selects its track (`motionPicked`).
- **Scenes:** one per trigger (load, scroll, hover, press, focus, state, loop), chosen from the scene menu. **＋ New scene…** adds one.
- **Timeline:** a ruler you can scrub, plus Play/Pause, Restart, Loop, speed (0.25×, 0.5×, 1×) and zoom. Drag a bar to move it, drag its edge to retime it, or drag a keyframe diamond. Times snap to 10 ms. Staggered tracks expand into one row per child. Space plays and pauses; ←/→ step 10 ms, or 100 ms with ⇧.
- **MotionInspector:**
  - **Animation tab:** trigger, timing, easing (curve chips, a bezier editor with draggable handles, or a spring editor that shows its `linear()` output), stagger, keyframes, a performance rating and the reduced-motion fallback.
  - **Presets tab:** 14 presets, applied to the selected element or track. A preset goes into the matching scene, which is created if it doesn't exist.
  - **Code tab:** the generated CSS, JS or JSON, with the selected track's block highlighted.
- **Custom code:** tracks whose generated block was edited by hand are read-only on the timeline. **Replace with generated code** regenerates them. If `motion.json` is invalid, the timeline is read-only and shows the errors.
- **Reduced motion:** the top-bar toggle previews the `prefers-reduced-motion` version.
- **Backend:**
  - Tauri commands: `motion_state` and `motion_write`.
  - preview-devserver endpoints, used by e2e: `/api/motion-state` and `/api/motion-write`.

`tests/e2e/animate.spec.ts` covers M11 in WebKit and Chromium: scrubbing, dragging bars and keyframes (the CSS is regenerated each time), inspector edits, presets, and read-only custom code.

### Animate polish and History (M12)

**Animate polish**
- **Preview state chips.** In the Motion inspector, chips for `:hover`, `:active`, `:focus` and the page's state classes hold that state in the preview.
  - The bridge `forceState` message copies the page's own `:hover`/`:active`/`:focus` rules with `[data-kiln-force~=…]` in place of the pseudo-class.
  - It reads linked stylesheets through `fetch` and `replaceSync`.
  - The playhead parks where that state's scene rests.
- **Perf warnings.** The timeline shows a `perf-warn` callout for the current scene's layout-heavy tracks (width/height, top/left and similar).
- **Time-pinned comments.** Double-click a lane to pin a comment to a track at a moment.
  - Comments are stored with a `motion` anchor (`sceneId`, `trackId`, `at`, `selector`).
  - A comment is orphaned when its track leaves `motion.json` and reopens when the track comes back.
  - Sending one attaches the track's spec and three native frames (at−0.1 s, at and at+0.1 s), and routes the run to the Motion role.

**History** (`/studio/<id>/history`)
- **Timeline.** Revisions are grouped by day, with All/Agent/Manual/Checkpoints filters. Each revision shows its prompt or comments.
- **Revision pages.** Any revision is served at `kiln-preview://…/p/<id>/~r/<revision>/<path>`, straight from the blob store.
- **Compare** with the previous revision, the current one, or a checkpoint:
  - side by side, with linked scrolling and changed, added and removed elements outlined (`kiln_preview::changed_elements`, an LCS over the element tree);
  - an overlay slider;
  - a code diff (`kiln_projects::diff_files`, using `similar`).
- **Replay** reloads both sides so their animations play again.
- **Checkpoints and restore.**
  - Name a revision as a checkpoint, with a note.
  - **Restore** first names the current HEAD as a checkpoint, then adds the old files as a new revision, so nothing is lost.
  - Export any revision as one HTML file or a ZIP.
- **Commands:** `history_list`, `history_brief`, `history_diff`, `history_marks`, `history_checkpoint`, `history_restore` and `history_export`.
- **Testing.** preview-devserver serves revisions pushed through `/api/revision`, so e2e tests use the real diff code.

### Content and decks (M13)

**Library** (`/library`)
- Skills, templates and craft guides are plain folders. Bundled ones are embedded in the app; yours live in `<app data>/library/{skills,templates,design-systems}`.
- All bundled content is original Kiln content with no brand names. Open Design skill and design-system folders can be imported.
- Skills and templates have category chips, search, a details drawer (the SKILL.md or TEMPLATE.md and its files) and **Use**, which opens Home with that skill or template chosen.
- **Add skill** imports a folder (after checking it has a `SKILL.md`) or writes a new one.
- A project's skill is added to the agent's system prompt on every run. The Studio top bar shows it as a chip you can remove.
- **Craft guides** (typography, color, accessibility, anti-slop, and more) are switched on or off for every run. The page shows the token cost.

**Design systems** (`/design-systems`)
- Filters (Bundled/Mine/Light/Dark), search and sort. Each system has a detail page with an Overview drawn from its tokens, DESIGN.md, Tokens (CSS/JSON), Files and Used by.
- **Import folder** checks for `DESIGN.md` (required), `tokens.css` and `assets/`, then copies the folder and writes its `manifest.json` from the parsed tokens.
- **Create with agent** opens a draft project: a specimen page, the base system's files (or neutral tokens), any reference stylesheets, and the hidden `design-system-author` skill. The brief is sent automatically. **Save to library** writes DESIGN.md, tokens.css and assets back as a design system. Editing your own system saves over it; bundled ones are copied.

**Decks**
- Deck projects use `<main class="deck">` with one `<section class="slide">` per slide (the deck rules are in the prompt, and there are deck skills).
- The bridge reports the slides and the one in view. The Studio shows a slide list, previous/next buttons, `n / N`, and ←/→ or Page Up/Down.

**Testing.** preview-devserver's `/api/library` runs the real library code on a folder per test, and serves fake-backend projects from their files.

### Export, Usage and release (M14)

**Export** (Studio → Export, or a project's menu)
- **PDF**: one long page, A4 or Letter pages (cut between sections where possible), or one page per slide for decks. Text stays selectable.
- **PNG**: the whole page, the first screen, the selected element or the current slide, at 1×, 2× or 3×.
- The **built-in engine** (macOS) loads the project in a hidden window in timeline mode (motion shown in its final state). It draws PDFs with `WKWebView createPDF` and merges them and makes PNGs with PDFKit.
- **Chromium-accurate** prints a single inlined HTML file with headless Chrome, Edge or Chromium, using the project's print styles. It is used only when one of them is installed; set `KILN_CHROME=<binary>` to choose one.
- Dev self-test: `KILN_DEV_EXPORT="<folder>|<out dir>" KILN_DEV_EXPORT_QUIT=1 npm run tauri dev` writes every export kind and logs to `kiln::export`.

**Usage** (`/usage`)
- Filters: 7, 30 or 90 days, project, chat, model and role.
- KPIs: tokens, requests, estimated cost, median time to first token, and errors and retries.
- Tokens per day as a stacked chart or a table.
- Tokens by role.
- Breakdowns by model, role, project or chat. Clicking a project filters the page.
- A request log, 20 rows per page, with a detail drawer.
- **Export CSV** writes the filtered log (RFC 4180, guarded against spreadsheet formulas).
- **Costs** come only from the prices you enter per model in Settings → Models. No default prices ship. Models without prices show "—".
- **Soft limit**: a dollar limit per 30 days, either total or per project, with a warning at 50–100%. It shows a toast once a day, and again when the limit is passed. It never blocks a request.

**Settings**
- **Privacy & network → Usage logs**: keep them for 3, 6 or 12 months or forever (older rows are pruned at startup and when you shorten the period). **Clear** asks first and can export a CSV before deleting.
- **Storage**: the projects folder and app data, each with Reveal in Finder; disk usage by kind; and **Clean up**, which deletes history files that no revision uses (left by deleted projects, and older than 10 minutes).

**Testing.** `tests/e2e/usage.spec.ts` covers the page, CSV, the soft limit and Settings. `projects.spec.ts` covers the PDF and PNG options. The Chromium test in `kiln-export` runs when `KILN_CHROME` is set.

### Tooltips and tours

Every button and control has a short tooltip on hover or keyboard focus. Add one to a new control with `data-tip="What it does"`; text after two spaces is shown as a shortcut (`data-tip="Undo  ⌘Z"`), and `data-tip-side` picks a side. One layer (`src/lib/ui/Tooltip.svelte`) draws them all and flips them to stay on screen.

Two guided tours, the Kiln tour on Home and the Studio tour, each play once, the first time that screen opens. You can replay them from **Help** in the sidebar or the **?** button in the Studio. Steps point at `data-tour="…"` attributes (`src/lib/tour/tours.ts`), and a unit test checks that every target exists. Settings → Appearance turns tooltips off and can make the tours play again. The e2e fake backend marks tours as seen unless a test passes `tours: true`.

Debug-build-only environment variables (release builds ignore them):

| Variable | Effect |
|---|---|
| `KILN_DATA_DIR` | Use this folder for `kiln.db` and logs instead of Application Support |
| `KILN_PROJECTS_DIR` | Create projects in this folder instead of `~/Documents/Kiln Projects` |
| `KILN_DEV_SECRETS=memory` | Keep secrets in memory instead of the encrypted file |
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

First run of the e2e suite needs `npx playwright install webkit chromium`. The provider, onboarding, chat, projects, roles, context, help and inspect suites run against a fake in-page Tauri backend (`tests/e2e/fake-backend.ts`). The inspect suite registers a real folder with preview-devserver and the fake forwards element-map requests to it; set `KILN_SHOTS=<dir>` to save WebKit screenshots.

## Layout

- `src/`: SvelteKit SPA (Svelte 5 runes). Shared code lives in `src/lib` and is imported as `#lib/…`.
- `src-tauri/`: thin Tauri glue (commands, protocol, native calls).
- `crates/kiln-*`: the core logic, testable without Tauri.
- `tools/`: dev-only binaries (`preview-devserver`, `mockllm`).
- `tests/e2e`, `tests/fixtures`: Playwright suites and fixture projects.

## Installing the DMG

Build it with `npm run tauri build`. The DMG is in `target/release/bundle/dmg/` (`Kiln_<version>_aarch64.dmg`). If the DMG step fails with "Not authorised to send Apple events to Finder", either allow your terminal to control Finder (System Settings → Privacy & Security → Automation) or skip the Finder window layout:

```bash
CI=true npm run tauri build -- --bundles dmg
```

The DMG is ad-hoc signed and not notarized, and there is no auto-updater. To install it:

1. Open the DMG and drag **Kiln** to **Applications**.
2. The first time, right-click Kiln in Applications and choose **Open**, then **Open** again. On recent macOS versions you may instead need System Settings → Privacy & Security → **Open Anyway**.
3. If macOS still says the app is damaged or can't be opened, remove the download quarantine:

```bash
xattr -dr com.apple.quarantine /Applications/Kiln.app
```

Keys stay in the encrypted `secrets.json` file, so a new build reads them without any prompt. (Updating from a build that kept keys in the Keychain: macOS asks once per key to let Kiln move them; choose **Allow**.) Your projects (`~/Documents/Kiln Projects`) and app data (`~/Library/Application Support/com.kiln.app`) are kept when you replace the app. To remove Kiln completely, delete the app and the app data folder.

## License

Kiln is released under the [MIT License](LICENSE).
