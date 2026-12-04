# Midnight

A calm dark system for product sites, launches and developer tools: deep navy backgrounds, soft light text, layered navy surfaces and a single cyan accent that reads like a signal light.

## Principles

- **Dark, not black.** Layer navy surfaces (`--color-bg` → `--color-surface` → `--color-surface-2`) to show depth instead of heavy shadows.
- **One glow.** Cyan (`--color-accent`) marks the main action, focus and key data. Use it sparingly so it stays bright.
- **Comfortable contrast.** Body text is off-white, never pure white; secondary text uses `--color-muted`.

## Color

| Token | Use |
|---|---|
| `--color-bg` | Page background (deep navy) |
| `--color-surface` | Cards, panels, inputs |
| `--color-surface-2` | Raised panels, hover states, code blocks |
| `--color-text` | Body text and headlines (soft white) |
| `--color-muted` | Secondary text, captions, axis labels |
| `--color-border` | Dividers and input borders |
| `--color-accent` | Primary buttons, links, focus rings, highlights |
| `--color-accent-soft` | Selected states, tags, info callouts |

Text on `--color-accent` uses `--color-accent-contrast` (dark navy).

## Typography

- Headlines: `--font-display` (system sans), weight `--display-weight`, tracking `--display-tracking`, line-height `--leading-tight`. Hero titles `--text-4xl`, section titles `--text-3xl`.
- Body: `--font-body` at `--text-base` / `--leading-body`. Keep measure under 70ch.
- Code and numbers: `--font-mono`, often in `--color-accent` for key values.

## Layout and spacing

- 4px scale (`--space-1` … `--space-9`). Sections use `--space-8` vertical padding on desktop, `--space-7` on mobile.
- Max content width about 1180px. Separate sections with `--color-surface` bands rather than rules.

## Components

- **Buttons:** 44px tall, `--radius-md`. Primary is cyan with navy text; secondary is `--color-surface-2`; ghost is a 1px `--color-border` outline.
- **Inputs:** 44px, `--radius-sm`, `--color-surface` fill, 1px `--color-border`, cyan focus ring.
- **Cards:** `--color-surface`, `--radius-lg`, 1px `--color-border`; `--shadow-md` only for floating menus and dialogs.
- **Badges:** status colors as text on `--color-surface-2`, never as solid fills.

## Don't

- Don't use pure black backgrounds or pure white text.
- Don't add a second bright hue next to the cyan.
- Don't put light-mode imagery with white backgrounds on dark surfaces.
