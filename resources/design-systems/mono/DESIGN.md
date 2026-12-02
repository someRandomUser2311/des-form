# Mono

A dark, information-dense system for tools, dashboards and developer products. Neutral greys, one cyan signal color, monospace for numbers and code, small radii.

## Principles

- **Data first.** Numbers are the hero: set them large in `--font-mono` with tabular figures.
- **Signal, not decoration.** Cyan (`--color-accent`) means "active", "selected" or "the thing to look at". Status colors (`--color-success`, `--color-warning`, `--color-danger`) only for status.
- **Dense but ordered.** Tight spacing inside components, clear gutters between them.

## Color

| Token | Use |
|---|---|
| `--color-bg` | App background |
| `--color-surface` | Panels, cards, table rows |
| `--color-surface-2` | Hover rows, inputs, nested panels |
| `--color-text` | Primary text |
| `--color-muted` | Labels, axes, secondary text |
| `--color-border` | 1px dividers |
| `--color-accent` | Active nav, focus rings, primary chart series, primary button |
| `--color-accent-soft` | Selected rows, badges |

Text on `--color-accent` uses `--color-accent-contrast`.

## Typography

- UI text: `--font-body` at `--text-base`. Labels are `--text-xs`, uppercase, letter-spacing 0.08em, `--color-muted`.
- Headlines: `--font-display`, weight `--display-weight`, tracking `--display-tracking`.
- Metrics, IDs, timestamps and code: `--font-mono` with `font-variant-numeric: tabular-nums`.

## Layout and spacing

- 4px scale. Panels use `--space-4`/`--space-5` padding; grid gaps `--space-4`.
- Dashboards: fixed 220px sidebar, fluid content, KPI row of 3–4 cards, then charts, then tables.

## Components

- **Buttons:** 32–36px tall, `--radius-md`. Primary is accent fill; secondary is `--color-surface-2` with a border.
- **Cards/panels:** `--color-surface`, 1px `--color-border`, `--radius-lg`, no shadow.
- **Tables:** 40px rows, hairline dividers, right-aligned numbers in mono.
- **Charts:** accent for the main series, `--color-muted` at 40% for comparisons. No 3D, no pie charts with more than 4 slices.

## Don't

- Don't use pure black or pure white.
- Don't use the accent for large backgrounds.
- Don't mix more than two font sizes in a table.
