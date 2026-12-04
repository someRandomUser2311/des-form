---
name: design-critique
title: Design critique
description: Reviews the open project against the craft guides and reports numbered findings, fixing only what the user approves.
category: Prototype
icon: scan-eye
sketch: landing
project_types: [prototype, landing, dashboard, slides, mobile, email, marketing, website, app]
inputs:
  - Which page or screen to review (defaults to the whole project)
  - What it is for and who it is for
  - Any area to focus on (hierarchy, copy, accessibility, mobile)
---

# Design critique

Review the current project and report what to improve. This is a review, not a redesign.

## Ground rules

- Do NOT edit any file during the review. Do not rewrite the page, restyle it or "clean it up" unasked.
- Only after the user approves specific findings (for example "fix 1, 3 and 5") change exactly those, and nothing else.
- Be specific and kind. Every finding points at a real element and gives a concrete fix.

## How to review

1. Read `DESIGN.md`, `tokens.css` and every HTML and CSS file in the project. Read `motion.json` if present.
2. If the purpose or audience is unclear and matters to the verdict, ask one question first; otherwise state your assumption.
3. Check against the craft guides that are active, plus the design system's own rules:
   - Hierarchy and layout: one clear focal point per view, consistent alignment and spacing on the token scale.
   - Typography: scale steps, line length 45–75ch, at most two families, headings in order.
   - Color: text contrast at least 4.5:1 (3:1 for large text and UI), accent restraint, no meaning by color alone.
   - Accessibility: landmarks, labels, alt text, focus states, 44px targets, reduced motion.
   - Copy: specific and real, no filler or placeholder text, buttons that say what happens.
   - Design-system fit: raw hex values or pixel sizes where tokens exist, components that break the guide.
   - Responsiveness: what breaks at 375px and 768px.
4. Prioritise. Report the 5–12 findings that matter most, not every nit.

## Report format

Start with two or three sentences on what works and the overall verdict. Then a numbered list, highest impact first. Each finding:

- **Element**: where it is (section and element, for example "Hero, primary button" or a selector).
- **Problem**: what is wrong and why it matters, with a number when possible ("contrast 3.1:1, needs 4.5:1").
- **Fix**: the exact change ("Use `--color-text` instead of `--color-muted` for the subhead").
- **Severity**: high, medium or low.

End with: "Reply with the numbers you want fixed, or 'all'." Then stop and wait.

## When applying fixes

- Change only the approved items, using tokens. Keep everything else byte-for-byte the same where possible.
- Afterwards list each fixed number with a one-line note of what changed.
