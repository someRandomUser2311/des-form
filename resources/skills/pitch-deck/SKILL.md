---
name: pitch-deck
title: Pitch deck
description: Builds a 10–14 slide investor deck in HTML with one idea per slide and speaker notes.
category: Slides
icon: presentation
sketch: deck
project_types: [slides, deck, presentation]
inputs:
  - Company name and a one-line description
  - The problem, the product and who pays
  - Traction, team and the raise (amount and use of funds)
  - Audience (seed investors, partners, an internal board)
---

# Pitch deck

Build a 10–14 slide investor deck as one `index.html` with a `styles.css` that uses the design-system tokens. See `references/slide-outline.md` for the default slide order and what each slide must answer.

## Before you start

- Read `DESIGN.md` and `tokens.css`.
- A pitch needs facts. If the brief is missing the problem, the product, traction or the raise, ask once in a short numbered list. If the user wants a draft anyway, use bracketed placeholders like `[ARR, month]` and never invent numbers that look real.

## Deck markup

- `<main class="deck">` containing one `<section class="slide">` per slide.
- Each slide is 16:9: `aspect-ratio: 16 / 9; width: min(100%, 1280px);` centred, with padding about `--space-8`. Slides stack vertically on screen with `--space-6` between them.
- The first heading in each slide is its title. Kiln's slide navigator lists slides by it, so make it short and specific.
- Speaker notes go in `<aside class="notes">` inside the slide. Hide them on screen (`.notes { display: none; }`). Write 2–5 sentences of what the presenter says, including numbers they should mention aloud.
- Print: `@media print { .slide { break-after: page; } }` and remove the gaps and shadows so each slide prints on its own page.

## Slide design

- One idea per slide. A title that states the point ("Teams lose 6 hours a week to handoffs"), not a label ("Problem").
- At most about 30 words of body text per slide; push detail into the notes.
- Title in `--font-display` at `--text-3xl`; the cover can use `--text-4xl`. Body at `--text-xl` so it reads from the back of a room.
- Numbers get big: one key metric per slide at `--text-4xl` with its label and period.
- Charts are hand-built inline SVG with labelled axes. Diagrams use simple shapes and the accent for the one thing that matters.
- Use the accent sparingly: one highlight per slide.
- Team slide: names and roles as text with initials avatars, unless the user supplies photos.

## Copy rules

- Specific and confident. No filler such as "We are disrupting the industry". Every claim should be checkable.
- Sentence case for titles.

## When done

List the slides by title, flag every placeholder the user must fill, and point out the weakest slide (usually traction or competition) with a suggestion to strengthen it.
