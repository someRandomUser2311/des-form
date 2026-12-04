---
name: pricing-page
title: Pricing page
description: Builds a pricing page with three tiers, a monthly/annual toggle, a comparison table and an FAQ.
category: Marketing
icon: badge-dollar-sign
sketch: pricing
project_types: [landing, marketing, website, prototype]
inputs:
  - Product name and who buys it
  - Plan names, prices and what each includes
  - Annual discount, if any
  - Common buyer questions
---

# Pricing page

Build a complete pricing page in `index.html`, `styles.css` and a small plain `app.js` for the billing toggle.

## Before you start

- Read `DESIGN.md` and `tokens.css`.
- Ask for real plan names, prices and limits if they are missing. If the user wants a draft, use clearly placeholder prices and say so; never present invented prices as final.

## Structure

1. **Header** with nav, matching any existing pages in the project.
2. **Intro**: a headline that frames value ("Pay for the seats you use"), one supporting line.
3. **Billing toggle**: Monthly / Annual as a two-option segmented control built from radio inputs or `button`s with `aria-pressed`. Show the annual saving as text ("Save 20%"). The toggle swaps prices with plain JS; store both prices in `data-monthly` and `data-annual` attributes.
4. **Three tier cards** in a row (stacked below 760px): name, one-line who-it-is-for, price with period ("/ month, billed annually"), primary button, and 4–7 included items. Highlight the recommended tier with a border in `--color-accent` and a "Most popular" label as text. Only one tier gets the accent button.
5. **Comparison table**: features as rows grouped by category, tiers as columns. Use a check icon (inline SVG with visually hidden "Included") or a short value ("5 projects"). Use "—" with hidden text "Not included". Sticky header row on desktop.
6. **FAQ**: 5–8 real questions (billing, cancelling, trials, limits, security) using `<details>`/`<summary>`.
7. **Final call to action** and **footer**.

## Details

- Prices use `font-variant-numeric: tabular-nums`, `--text-3xl` for the amount and `--text-sm` for the period.
- Keep card heights aligned; the buttons line up across cards.
- Tap targets at least 44px. Toggle state is announced, not shown by color alone.
- Comparison table uses `<th scope="col">` and `<th scope="row">` and scrolls horizontally on small screens inside a labelled region.
- Put entrance animations in `motion.json`.

## Copy rules

- Plan names describe the buyer or scale, not gems or metals unless the user wants it.
- Feature lines are concrete ("Unlimited projects", "SSO with SAML"), not vague ("Advanced features").

## When done

List the tiers and prices shown, flag any placeholder values, and explain how the toggle works.
