---
name: weekly-update
title: Weekly update deck
description: Turns pasted notes into a short status deck covering highlights, metrics, risks and next steps.
category: Slides
icon: calendar-range
sketch: deck
project_types: [slides, deck, presentation, report]
inputs:
  - Raw notes for the week (paste anything)
  - Team or project name and the date range
  - Who reads it (team, leadership, a client)
  - Metrics to track week over week
---

# Weekly update deck

Turn the user's notes into a short, scannable status deck in one `index.html` with a `styles.css` that uses the design-system tokens.

## Before you start

- Read `DESIGN.md` and `tokens.css`.
- If no notes were pasted, ask for them, plus the team name and the week. If notes exist but lack metrics or owners, build the deck and mark gaps as `[owner?]` or `[number?]`.
- Use only facts from the notes. Do not invent progress, numbers or names. If something is ambiguous, keep the user's wording.

## Deck markup

- `<main class="deck">` containing `<section class="slide">` elements, each 16:9 (`aspect-ratio: 16 / 9`, max width about 1280px, centred), stacked vertically with `--space-6` between them.
- The first heading in each slide is its title; Kiln's slide navigator lists slides by it.
- Speaker notes in `<aside class="notes">` inside each slide, hidden on screen. Use them for detail that did not fit.
- `@media print { .slide { break-after: page; } }` so each slide prints on its own page.

## Slides (5–8 total)

1. **Cover**: team or project name, "Week of <date>", overall status as a word ("On track", "At risk", "Off track") with a matching badge using `--color-success`, `--color-warning` or `--color-danger`. Always show the word, not only the color.
2. **Summary**: three bullets a busy reader needs if they read nothing else.
3. **Highlights**: 3–5 shipped or decided items, each one line, past tense, with owner.
4. **Metrics**: 2–4 tiles with this week's value, last week's value and the change. Numbers use `font-variant-numeric: tabular-nums`. Add a small inline SVG trend if there are several weeks of data.
5. **Risks and blockers**: each with impact, owner and the ask ("Need a decision on X by Thursday").
6. **Next week**: 3–5 commitments with owners.
7. Optional: **Decisions needed** or **Appendix** for detail.

## Style

- Titles in `--font-display`, `--text-2xl` to `--text-3xl`; body at `--text-lg` or `--text-xl`.
- Keep each slide under about 40 words. Lists, not paragraphs.
- One accent use per slide, usually the status or the key number.

## When done

Give the overall status in one sentence, list any gaps you marked for the user to fill, and offer to keep the same structure for next week.
