---
name: transactional-email
title: Transactional email
description: Builds a table-based, inline-styled 600px HTML email that renders reliably in mail clients.
category: Email
icon: mail
sketch: email
project_types: [email]
inputs:
  - Which email (receipt, password reset, welcome, shipping update, invite)
  - Product name and sender
  - The data the email shows (order lines, links, codes)
  - The one action the reader should take
---

# Transactional email

Build one HTML email in `index.html` that works in common mail clients, including older desktop ones.

## Before you start

- Read `DESIGN.md` and `tokens.css` for the palette, fonts and tone.
- `tokens.css` cannot be used in email: mail clients ignore external stylesheets and CSS variables. Copy the token values you need (hex colors, font stacks, sizes) inline as literal values. Add an HTML comment at the top mapping each value to its token name so the user can keep them in sync.
- If the email type or its data is missing, ask once. Otherwise use realistic sample data and mark merge fields as `{{first_name}}`, `{{order_number}}` and so on.

## Structure

- `<!DOCTYPE html>`, `lang`, `<meta charset>`, viewport meta, and a `<title>`.
- A hidden preheader `<div>` with 40–90 characters of preview text.
- Outer `<table role="presentation" width="100%">` with the background color, containing a centred inner table 600px wide (`width="600"` plus `style="max-width:600px;width:100%"`).
- Rows: logo or wordmark (text is fine), headline, short body, the key data block (order lines, code, details table), one bulletproof button, secondary info, footer with address, why they got this email and a preferences link where relevant.

## Code rules

- Layout with tables only (`role="presentation"`, `cellpadding="0"`, `cellspacing="0"`, `border="0"`). No flexbox, grid, positioning or floats.
- All styles inline on elements. A small `<style>` block in the head is allowed only for a mobile media query and link resets.
- Font stacks are web-safe system fonts from the token values; no web fonts.
- Buttons: a table cell with background color and padding wrapping an `<a>` with display block, 44px or taller, with the text color set inline.
- Images: absolute or placeholder URLs, explicit `width`/`height`, `alt` text, `display:block`, `border:0`. The email must still make sense with images off.
- No JavaScript, no forms, no video, no background images critical to meaning.
- Body text 16px, line-height about 1.5; headline 24–28px. Text contrast at least 4.5:1.
- Keep total size under about 100KB.

## Copy

- Subject line suggestion and preheader included in a comment at the top.
- Say what happened and what to do next in the first two lines. Transactional, not promotional.

## When done

Give the suggested subject and preheader, list the merge fields, and note that tokens were inlined and must be updated by hand if the design system changes.
