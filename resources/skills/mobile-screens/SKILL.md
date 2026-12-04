---
name: mobile-screens
title: Mobile app screens
description: Lays out 3–6 connected phone-sized app screens side by side on one canvas.
category: Mobile app
icon: smartphone
sketch: mobile
project_types: [prototype, mobile, app]
inputs:
  - What the app does and who uses it
  - The flow or screens to show (for example sign in, home, detail, checkout)
  - Platform feel (iOS-like, Android-like or neutral)
  - Any real content to show
---

# Mobile app screens

Show 3–6 screens of a phone app in one `index.html`, laid out side by side on a canvas so the user can see the flow at a glance.

## Before you start

- Read `DESIGN.md` and `tokens.css`.
- If the brief does not say what the app does or which screens to show, ask once. If it names only the app, choose a core flow (for example: home, list, detail, action, confirmation) and say which screens you picked.

## Canvas

- Page background `--color-surface-2`. Screens sit in a horizontal row with `--space-7` gaps, wrapping if needed, with page padding `--space-8`.
- Each screen is a frame 390×844px (`--radius-lg` corners or larger, 1px `--color-border`, `--shadow-md`), with overflow hidden.
- Above each frame, a small caption in `--text-sm` `--color-muted`: the step number and screen name ("2 — Order details").
- Optionally draw simple arrows (inline SVG) between frames to show the flow.

## Inside each screen

- Status bar (time, signal and battery as simple shapes) 44–54px; a top app bar with title and up to two actions; content; and a bottom tab bar of 3–5 items or a primary action bar where appropriate.
- Side padding `--space-4` to `--space-5`. Body text at `--text-base`, never smaller than `--text-xs` for labels.
- Every tap target is at least 44×44px, including icons and list rows. Space targets at least 8px apart.
- Icons are inline SVG with consistent stroke width. No emoji as icons.
- Primary action sits within thumb reach near the bottom on action screens.
- Show realistic content: real-looking names, prices, times and states. Include at least one non-happy state across the set (empty, loading or error) if it fits the flow.

## Connected flow

- Keep the same app bar, tab bar and spacing on every screen so they read as one app.
- Optionally make frames link to each other with anchors, but a static canvas is fine.

## Accessibility

- Each frame is a `section` with an `aria-label` naming the screen. Headings in order inside each frame.
- Contrast at least 4.5:1 for text; never rely on color alone for states.
- Put any transitions or entrance animations in `motion.json`.

## When done

List the screens in order with one line each, call out assumptions about the flow, and suggest the next screen or state worth designing.
