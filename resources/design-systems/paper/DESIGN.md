# Paper

A clean, friendly system for apps, onboarding flows and prototypes. Soft white surfaces, generous rounding, a fresh green accent and a geometric display face.

## Principles

- **Friendly and clear.** Short sentences, sentence case, one idea per screen.
- **Soft depth.** Cards float gently (`--shadow-md`) on an off-white background; borders are light.
- **Green means go.** `--color-accent` is for the primary action and positive progress only.

## Color

| Token | Use |
|---|---|
| `--color-bg` | Screen background |
| `--color-surface` | Cards, sheets, inputs |
| `--color-surface-2` | Secondary fills, segmented controls, empty states |
| `--color-text` | Primary text |
| `--color-muted` | Hints, secondary text |
| `--color-border` | Dividers and input borders |
| `--color-accent` | Primary buttons, progress, toggles on |
| `--color-accent-soft` | Selected chips, success backgrounds |

Text on `--color-accent` uses `--color-accent-contrast`.

## Typography

- Headlines: `--font-display`, weight `--display-weight`, tracking `--display-tracking`. Screen titles `--text-2xl`–`--text-3xl`.
- Body: `--font-body`, `--text-base`, `--leading-body`. Hints `--text-sm` in `--color-muted`.

## Layout and spacing

- 4px scale. Mobile screens use `--space-5` side padding; cards use `--space-5` inside.
- Stack vertically with `--space-4` between related items and `--space-6` between groups.

## Components

- **Buttons:** 48px tall on mobile, 40px on desktop, `--radius-pill`. Primary is accent; secondary is `--color-surface-2`.
- **Inputs:** 44px, `--radius-sm`, 1px `--color-border`, accent focus ring.
- **Cards:** `--color-surface`, `--radius-md`, `--shadow-md` when floating, else a 1px border.
- **Progress dots:** 8px circles, the current one widens to a 20px pill in the accent.

## Don't

- Don't use all caps for more than one or two words.
- Don't use dark backgrounds for whole screens.
- Don't put two primary buttons on one screen.
