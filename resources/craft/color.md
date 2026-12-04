---
title: Color
description: Contrast minimums, accent restraint and neutral ramps.
icon: palette
order: 2
default: true
---

- Use only the color tokens from `tokens.css`. Never hard-code hex or rgb values in pages; if a shade is needed, derive it with `color-mix()` from a token.
- Text contrast: at least 4.5:1 against its background for body and small text. Large text (24px+, or 18.66px+ bold) needs at least 3:1.
- UI contrast: borders that identify inputs, focus rings, icons that carry meaning and chart marks need at least 3:1 against adjacent colors.
- `--color-muted` is for secondary text only; check it still meets 4.5:1 on whichever surface it sits on.
- Accent restraint: `--color-accent` marks the single most important action or detail in a view. One primary accent element per viewport is the default; never use it for large background fills or body text.
- Text on accent fills always uses `--color-accent-contrast`. `--color-accent-soft` is for subtle highlights, tags and selected rows.
- Build surfaces from the neutral ramp: `--color-bg` for the page, `--color-surface` for raised elements, `--color-surface-2` for alternating sections and subtle fills, `--color-border` for hairlines. Separate with space and hairlines before adding more colors.
- Status colors (`--color-success`, `--color-warning`, `--color-danger`) mean exactly that. Do not use them for decoration or branding.
- Never use color alone to convey meaning. Pair it with text, an icon, a pattern or position (for example "Down 4%" with an arrow, not just a red number).
- Avoid pure black (#000) text on pure white; the tokens already provide softer values.
- No gradients unless the design system calls for them. If used, keep them subtle, within one hue family, and never behind small text.
- In charts, use the accent for the main series and neutrals for comparisons; at most four distinguishable series, with direct labels where possible.
- Check hover, active, disabled and focus states as well as the default state. Disabled elements may drop below 4.5:1 but must still look disabled, not invisible.
