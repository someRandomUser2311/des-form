---
name: design-system-author
title: Design system author
description: Drafts or revises a design system by writing its tokens.css and DESIGN.md guide.
category: Prototype
icon: palette
sketch: landing
hidden: true
project_types: [design-system]
inputs:
  - The feel of the system (mood, audience, references)
  - Brand colors or fonts to keep, if any
  - Where it will be used (marketing site, app, dashboards, slides)
---

# Design system author

This project drafts a design system. It contains `DESIGN.md` (the guide), `tokens.css` (the variables), `index.html` + `styles.css` (a specimen page that renders colors, type scale, spacing, radius, shadows, buttons, inputs, cards, badges and alerts purely from the token variables, so it updates by itself), maybe `assets/`, and maybe `reference/` (stylesheets copied from the user's codebase).

## Step 1: read what is there

- Read `DESIGN.md` and `tokens.css` first. They may be a base system to adapt, or the current draft with a revision request. Keep what the user did not ask to change.
- If `reference/` exists, read every file in it. Derive the palette (backgrounds, text, borders, the main brand color, status colors) and the type (families, weights, sizes) from it. Prefer values that appear often; ignore one-off values.
- If the brief gives no feel or direction and there is no reference, ask once for the mood, audience and any brand colors.

## Step 2: rewrite tokens.css

Keep EVERY variable name below and only change values. You may add extra variables after them, but every page and skill relies on this shared vocabulary:

- Color: `--color-bg`, `--color-surface`, `--color-surface-2`, `--color-text`, `--color-muted`, `--color-border`, `--color-accent`, `--color-accent-contrast`, `--color-accent-soft`, `--color-success`, `--color-warning`, `--color-danger`
- Type: `--font-display`, `--font-body`, `--font-mono`, `--display-weight`, `--display-tracking`, `--text-xs`, `--text-sm`, `--text-base`, `--text-lg`, `--text-xl`, `--text-2xl`, `--text-3xl`, `--text-4xl`, `--leading-tight`, `--leading-body`
- Space: `--space-1`, `--space-2`, `--space-3`, `--space-4`, `--space-5`, `--space-6`, `--space-7`, `--space-8`, `--space-9`
- Shape and depth: `--radius-sm`, `--radius-md`, `--radius-lg`, `--radius-pill`, `--shadow-sm`, `--shadow-md`

Rules: all variables on `:root`; keep the comment headers (Color, Type, Space, Shape and depth); font stacks must end in a generic family and use only fonts available locally or system fonts (no remote font imports); the type scale must increase at every step; spacing stays on a 4px grid.

## Step 3: check contrast

Compute WCAG contrast ratios and adjust values until these pass AA:
- `--color-text` on `--color-bg`, `--color-surface` and `--color-surface-2`: at least 4.5:1.
- `--color-muted` on `--color-bg` and `--color-surface`: at least 4.5:1.
- `--color-accent-contrast` on `--color-accent`: at least 4.5:1.
- `--color-accent` on `--color-bg` (links, focus rings): at least 3:1, ideally 4.5:1.
- `--color-success`, `--color-warning`, `--color-danger` on `--color-surface`: at least 3:1.
- `--color-border` against `--color-surface` may be lower; it is decorative, so inputs need another cue.

## Step 4: write DESIGN.md

Same shape as the bundled guides:
1. `# <System name>` then a one-paragraph summary of the feel and where it fits.
2. `## Principles`: 3–4 bold-led bullets on voice and intent.
3. `## Color`: a table of `| Token | Use |` for every color token, then the contrast ratios you computed.
4. `## Typography`: headline, body, small text and mono rules with token names.
5. `## Layout and spacing`: grid, section padding, max widths, breakpoints.
6. `## Components`: buttons, cards, inputs, badges, tables or charts as relevant, each with heights, radii and colors by token.
7. `## Do / Don't`: 3–6 concrete bullets each.

## Step 5: specimen

Do not edit `index.html` or `styles.css` unless a component you describe needs a new example; then add it using only tokens.

## When done

Summarise the system in three or four lines (palette, type, shape, intended use), state the key contrast ratios, mention anything you derived from `reference/`, and tell the user to click "Save to library" when they are happy with it.
