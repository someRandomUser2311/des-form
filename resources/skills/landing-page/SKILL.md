---
name: landing-page
title: Landing page builder
description: Builds a complete marketing landing page with a hero, proof, features, a pricing teaser and a footer.
category: Landing page
icon: layout-template
sketch: landing
project_types: [prototype, landing, marketing, website]
inputs:
  - What the product is and who it is for
  - The one action the page should drive (sign up, book a demo, download)
  - Any real facts to use (customers, numbers, quotes, prices)
  - Tone (calm, bold, technical, playful)
---

# Landing page builder

Build one long-scrolling marketing page in `index.html` with a `styles.css` that uses only the design-system tokens.

## Before you start

- Read `DESIGN.md` and `tokens.css`. Follow the guide's principles, accent rules and component shapes.
- If the brief does not say what the product does, who it is for, or what the main action is, ask once in a short list. Otherwise start building and note your assumptions at the end.
- Never invent customer names, logos, awards or statistics and present them as real. Use clearly marked placeholders such as `[Customer name]` or plausible ranges the user can replace, and say so when you finish.

## Structure (in this order)

1. **Header**: wordmark (text or inline SVG), 3–5 nav links, one primary button. Sticky is fine; keep it under 72px tall.
2. **Hero**: a headline of 4–10 words that states the outcome, a 1–2 sentence subhead that says how, the primary call to action and one secondary link. Add a product visual built from HTML/CSS or inline SVG (a mock screen, a diagram), not a decorative blob. Headline in `--font-display` at `--text-4xl`, tracking `--display-tracking`.
3. **Proof strip**: a row of customer wordmarks as styled text placeholders, or one strong metric with its source.
4. **Features**: 3–6 features. Vary the layout: alternate text/visual rows, or one large feature plus a small grid. Each has a specific title and one or two sentences of concrete benefit.
5. **How it works or a deeper section**: steps, a workflow diagram, or a single quote with name and role.
6. **Pricing teaser**: one or two plans with price, the key limit, and a link to full pricing.
7. **Final call to action**: restate the outcome in one line with the primary button.
8. **Footer**: product links, company links, legal links, small print in `--color-muted`.

## Layout and tokens

- Max content width about 1120–1200px, centred, side padding `--space-5` on mobile and `--space-7` on desktop.
- Section padding `--space-8` to `--space-9` vertically. Use `--color-surface-2` to alternate sections instead of borders everywhere.
- Use the accent for the main call to action and at most one other detail per viewport.
- Responsive: single column below 760px; check 375px, 768px and 1440px widths.

## Copy rules

- Write real, specific copy for this product. No lorem ipsum, no "Unlock the power of", no "seamless" or "revolutionary".
- Buttons say what happens: "Start free trial", "Book a 20-minute demo".
- Sentence case for headings and buttons.

## Accessibility

- Landmarks: `header`, `nav`, `main`, `footer`; one `h1`, headings in order.
- Visible focus styles, 44px minimum tap targets, alt text on meaningful images, `aria-hidden="true"` on decorative SVG.
- Put entrance and scroll animations in `motion.json`, not in CSS or JS.

## When done

Summarise the sections, list any placeholders the user should replace, and suggest one or two next steps (a pricing page, a mobile check).
