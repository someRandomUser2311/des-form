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

## Layout

- `src/`: SvelteKit SPA (Svelte 5 runes). Shared code lives in `src/lib` and is imported as `#lib/…`.
- `src-tauri/`: thin Tauri glue (commands, protocol, native calls).
- `crates/kiln-*`: the core logic, testable without Tauri.

## Installing the DMG

The DMG is not notarized. After dragging Kiln to Applications, right-click it and choose **Open** the first time.
