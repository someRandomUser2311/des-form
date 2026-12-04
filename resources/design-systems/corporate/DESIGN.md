# Corporate

A crisp, dependable system for business sites, internal tools and reports: cool slate neutrals, white cards, system sans type and one blue accent. It should feel organized and trustworthy, never flashy.

## Principles

- **Clarity first.** Plain language, strong hierarchy, generous alignment. Every screen answers "what do I do next?"
- **Blue means action.** `--color-accent` marks links and the primary button. Status colors are for status only.
- **Structure over decoration.** Use cards, borders and a steady grid instead of illustration or ornament.

## Color

| Token | Use |
|---|---|
| `--color-bg` | Page background (cool off-white) |
| `--color-surface` | Cards, inputs, tables, menus |
| `--color-surface-2` | Alternating rows and sections, subtle fills |
| `--color-text` | Body text and headlines (deep slate) |
| `--color-muted` | Secondary text, captions, table headers |
| `--color-border` | Dividers, card and input borders |
| `--color-accent` | Primary buttons, links, focus rings, active nav |
| `--color-accent-soft` | Selected rows, info callouts, tags |

Text on `--color-accent` uses `--color-accent-contrast`.

## Typography

- Headlines: `--font-display` (system sans), weight `--display-weight`, tracking `--display-tracking`, line-height `--leading-tight`. Hero titles `--text-4xl`, section titles `--text-3xl`, card titles `--text-xl`.
- Body: `--font-body` at `--text-base` / `--leading-body`. Tables and dense UI use `--text-sm`.
- Labels: `--text-xs`, uppercase, letter-spacing 0.08em, weight 600, in `--color-muted`.

## Layout and spacing

- 4px scale (`--space-1` … `--space-9`). Sections use `--space-8` vertical padding on desktop, `--space-7` on mobile.
- 12-column grid, max width about 1200px. Cards in a grid use `--space-5` gaps.

## Components

- **Buttons:** 40px tall, `--radius-md`. Primary is accent fill; secondary is `--color-surface` with a 1px `--color-border`; ghost has no border.
- **Inputs:** 40px, `--radius-sm`, 1px `--color-border`, 2px accent focus ring.
- **Cards:** `--color-surface`, `--radius-md`, 1px `--color-border`, `--shadow-sm`; `--shadow-md` only for menus and dialogs.
- **Tables:** header row in `--color-surface-2`, hairline row dividers, numbers right-aligned.

## Don't

- Don't use gradients, glows or more than one accent hue.
- Don't round corners beyond `--radius-lg` except pills and avatars.
- Don't use the accent for decoration or large background fills.
