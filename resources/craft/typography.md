---
title: Typography
description: Type scale, line length, leading and hierarchy rules.
icon: type
order: 1
default: true
---

- Use the type scale tokens (`--text-xs` … `--text-4xl`). Never set ad-hoc font sizes; if a size is missing, pick the nearest step.
- Use at most two families: `--font-display` for headlines and `--font-body` for everything else. `--font-mono` is only for code, IDs and tabular figures.
- Body text is at least 16px (`--text-base`) on screens; captions and labels never go below 12px (`--text-xs`).
- Keep line length between 45 and 75 characters for running text. Set `max-width: 65ch` (or similar) on paragraphs, not on whole sections.
- Leading: body text uses `--leading-body` (about 1.5–1.7). Headlines use `--leading-tight` (about 1.05–1.2). Never set line-height below 1 on text that can wrap.
- Headlines use `--display-weight` and `--display-tracking`. Large display text can be tracked slightly tighter; small uppercase labels need positive tracking (0.06–0.14em).
- Build hierarchy with size, weight and space before color. Adjacent levels should differ by at least one clear scale step; avoid three sizes that look almost the same.
- Use no more than three sizes in one component (for example a card: title, body, meta).
- Keep weights to two or three per page (for example 400, 600, 700). Never fake bold or italic.
- Space above a heading is larger than space below it, so the heading belongs to what follows.
- Use sentence case for headings, buttons and labels. Avoid long runs of uppercase; reserve it for short eyebrows.
- Align text left (or start) by default. Centre only short headlines and single lines; never centre paragraphs longer than three lines.
- Numbers in tables, prices and metrics use `font-variant-numeric: tabular-nums` and align right.
- Avoid widows in headlines: use `text-wrap: balance` on headings and `text-wrap: pretty` on paragraphs.
- Use real typographic characters: curly quotes, an en dash for ranges (9–5), an em dash or spaced en dash for breaks, and a real ellipsis.
- Links in body text are distinguishable without color (underline at rest or on hover plus a visible focus state).
