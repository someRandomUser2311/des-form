---
name: wireframe-to-hifi
title: Wireframe to hi-fi
description: Rebuilds a sketch, wireframe or screenshot as polished HTML in the project's design system.
category: Prototype
icon: wand-sparkles
sketch: split
vision: true
project_types: [prototype, landing, dashboard, mobile, app, website]
inputs:
  - The sketch, wireframe or screenshot image
  - What the screen is for
  - What to keep exactly and what you may improve
  - Target width (mobile, tablet or desktop)
---

# Wireframe to hi-fi

Turn an attached image (hand sketch, wireframe or screenshot) into a polished, working HTML page that uses the project's design system.

## Before you start

- If no image is attached, ask for one. If the image is unreadable in places, say which parts and how you interpreted them.
- Read `DESIGN.md` and `tokens.css`. The output must look like this design system, not like the source image's colors or fonts.

## Read the image first

Before writing code, write a short inventory for yourself:
1. Overall layout: columns, regions, approximate proportions and the target width.
2. Every element top to bottom: headings, text blocks, images, buttons, inputs, lists, tables, nav.
3. Hierarchy: what is biggest and most important.
4. Annotations or handwritten notes, which are instructions, not content.

## Rebuild

- Keep the layout, order and hierarchy of the source. Do not add sections that are not there or drop ones that are.
- Map everything to tokens: colors to `--color-*`, sizes to `--text-*`, gaps to `--space-*`, corners to `--radius-*`, elevation to `--shadow-*`. Snap measurements to the nearest step on the scale.
- Replace scribbles and "xxx" text with real, specific copy that fits the purpose. Replace image boxes with CSS or inline SVG illustrations or neutral placeholders with a clear label.
- Use semantic HTML: `header`, `nav`, `main`, `section`, `footer`, real `button` and `a` elements, `label` for every input.
- Make it responsive even if the sketch shows one size: single column below 760px.
- Icons are inline SVG with a consistent stroke; no emoji.

## Polish

- Align everything to a grid. Consistent spacing between similar items.
- Tap targets at least 44px, visible focus states, contrast of at least 4.5:1 for text.
- Add hover and focus states the sketch could not show. Put entrance animations in `motion.json`.

## When done

Summarise what you built, list where you deviated from the source and why, and list any parts of the image you were unsure about.
