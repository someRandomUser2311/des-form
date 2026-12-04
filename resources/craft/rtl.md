---
title: RTL & bidi
description: Layout and text rules for right-to-left and mixed-direction content.
icon: languages
order: 8
default: false
---

- Set `dir="rtl"` and the correct `lang` on `<html>` for right-to-left pages (for example Arabic, Hebrew, Persian, Urdu). For mixed content, set `dir` on the element that holds the other-direction text, or use `dir="auto"` for user-generated text.
- Use CSS logical properties everywhere: `margin-inline-start/end`, `padding-inline`, `inset-inline-start`, `border-inline-start`, `text-align: start/end`, `inline-size`, `block-size`. Never use left/right for layout that should flip.
- Flexbox and grid follow the writing direction automatically; do not reverse them manually with `row-reverse` for RTL.
- Mirror directional icons: back/forward arrows, chevrons in breadcrumbs and pagination, send icons, progress direction, sliders and "reply" icons. Use `:dir(rtl)` or `[dir="rtl"]` with `transform: scaleX(-1)`.
- Do not mirror icons that represent real objects or have fixed meaning: checkmarks, clocks, media play buttons, search magnifiers and logos. Chart time axes usually stay left to right; follow the locale's convention.
- Numbers: Western digits stay left to right inside RTL text. Use `unicode-bidi: isolate` or the `<bdi>` element around numbers, codes, usernames, file names and mixed-direction snippets so punctuation does not jump.
- Phone numbers, prices with currency codes, dates in numeric form and code samples should be wrapped with `dir="ltr"` when they must read left to right.
- Use `Intl.NumberFormat` and `Intl.DateTimeFormat` with the page locale for numbers, currency and dates in scripts.
- Fonts: pick a body stack that includes a good face for the script; Arabic often needs a larger size (about 1.1–1.2×) and more line height for legibility. Do not apply negative letter-spacing or uppercase transforms to scripts that have no case or that connect letters.
- Text alignment uses `start`, so headings and paragraphs align to the right in RTL automatically.
- Form fields: inputs for email, URL and phone use `dir="ltr"`; labels, hints and errors follow the page direction.
- Animations and transitions that slide in from a side should come from the inline-start side in both directions.
- Check every page in both directions: shadows with x-offsets, asymmetric radii and background positions may need logical equivalents or flipped values.
