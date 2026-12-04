---
name: social-ads
title: Social ad set
description: Designs one ad message at 1:1, 4:5 and 9:16 as side-by-side artboards ready to export as PNG.
category: Marketing
icon: megaphone
sketch: event
project_types: [marketing, social, ad]
inputs:
  - The product, offer or event being promoted
  - The single message and call to action
  - Any facts to include (date, price, place)
  - Imagery or product visuals available
---

# Social ad set

Design one message as three artboards on a single canvas in `index.html` with `styles.css`: square 1:1, portrait 4:5 and vertical 9:16.

## Before you start

- Read `DESIGN.md` and `tokens.css`.
- If the message or call to action is missing, ask once: "What is the one thing this ad should make people do, and what is the offer?" Use only facts the user gives; mark unknowns as `[date]`, `[price]`.

## Canvas

- Page background `--color-surface-2`, padding `--space-8`. Artboards sit in a row, aligned to the top, `--space-7` apart, each with a caption above it ("1:1 — 1080×1080").
- Artboards are built at exact export sizes: 1080×1080, 1080×1350 and 1080×1920 px. If they are too big to view, scale the whole row with a CSS `transform: scale()` on a wrapper, never by changing the artboard sizes.
- Each artboard is a `section` with `overflow: hidden`, a stable `id` (`ad-1x1`, `ad-4x5`, `ad-9x16`) and an `aria-label`, so it can be exported as a PNG on its own.

## Composition

- One message, the same in all three. Headline of 3–8 words, an optional supporting line, and a call to action shaped like a button.
- Type is large: headline about 88–120px in `--font-display` with `--display-tracking`; supporting text at least 40px. It must read on a phone at a glance.
- Rearrange for each ratio rather than stretching: 1:1 balanced, 4:5 stacked with more room for the visual, 9:16 with key content kept out of the top 250px and bottom 340px (platform interface areas).
- Keep at least 64px safe margins inside every artboard.
- Visuals: product mock-ups in HTML/CSS, inline SVG shapes or local images from `assets/`. No remote images.
- Brand: wordmark or logo in a consistent corner on all three.
- Use the accent for the call to action or one key word, not everything.

## Checks

- Text covers well under a third of the area; contrast at least 4.5:1 even over imagery (add a solid panel behind text if needed).
- No tiny legal text below 28px.
- Ads are static: no animation needed. If the user wants a motion version, put it in `motion.json`.

## When done

List the three sizes with their ids, note what changes between ratios, and tell the user each artboard can be exported as a PNG.
