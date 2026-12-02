# Editorial

A calm, print-inspired system: warm paper backgrounds, a serif display face for headlines and one terracotta accent. It should feel like a well-made magazine, not a SaaS template.

## Principles

- **Quiet confidence.** Big serif headlines, generous whitespace, few elements per section.
- **One accent.** Terracotta (`--color-accent`) marks the single most important action or detail in a view. Never use it for large fills.
- **Rules, not boxes.** Separate content with hairlines (`--color-border`) and space before reaching for cards or shadows.

## Color

| Token | Use |
|---|---|
| `--color-bg` | Page background (warm paper) |
| `--color-surface` | Raised surfaces: cards, inputs, menus |
| `--color-surface-2` | Alternating sections, subtle fills |
| `--color-text` | Body text and headlines |
| `--color-muted` | Secondary text, captions, metadata |
| `--color-border` | Hairlines and input borders |
| `--color-accent` | Primary buttons, links on hover, eyebrows |
| `--color-accent-soft` | Tags and highlighted backgrounds |

Text on `--color-accent` uses `--color-accent-contrast`.

## Typography

- Headlines: `--font-display`, weight `--display-weight`, tracking `--display-tracking`, line-height `--leading-tight`. Hero titles use `--text-4xl`, section titles `--text-3xl`.
- Body: `--font-body` at `--text-base` / `--leading-body`. Keep measure under 68ch.
- Eyebrows: `--text-xs`, uppercase, letter-spacing 0.14em, weight 700, in `--color-accent`.

## Layout and spacing

- Use the 4px scale (`--space-1` … `--space-9`). Section padding is `--space-8` vertically on desktop, `--space-7` on mobile.
- Max content width about 1120px. Two-column heroes at ≥ 900px, single column below.

## Components

- **Buttons:** pill shape (`--radius-pill`), height 44px. Primary is ink (`--color-text`) on paper; the accent button is reserved for the single main call to action.
- **Cards:** `--color-surface`, `--radius-md`, 1px `--color-border`, no shadow unless floating.
- **Links:** underline on hover only.

## Don't

- Don't use gradients, glassmorphism or neon colors.
- Don't use more than two type sizes in one card.
- Don't put the accent on more than one element per viewport.
