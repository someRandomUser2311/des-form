---
name: dashboard
title: Dashboard composer
description: Composes a 1440px desktop dashboard with KPI tiles, hand-built SVG charts and tables filled with realistic sample data.
category: Dashboard
icon: gauge
sketch: dash
project_types: [prototype, dashboard, app]
inputs:
  - What the dashboard tracks and who reads it
  - The 3–5 numbers that matter most
  - Time range and comparison period
  - Any real data or column names to use
---

# Dashboard composer

Build a desktop dashboard at 1440px wide in `index.html`, `styles.css` and, only if needed, a small `app.js`.

## Before you start

- Read `DESIGN.md` and `tokens.css`. Dashboards should feel calm: neutral surfaces, one accent for the primary series.
- If the brief does not say what is being measured or for whom, ask once: "What does this dashboard track, who reads it, and which 3–5 numbers matter most?" If the user gives a domain only, pick sensible metrics and say which you chose.

## Layout

- App shell: left sidebar 220–240px with product name and 5–8 nav items (one active), a top bar with page title, date range control and a user avatar (initials in a circle).
- Content area padding `--space-6`. Grid gap `--space-4` or `--space-5`.
- Row 1: 3–5 KPI tiles. Each tile: label in `--text-sm` `--color-muted`, value in `--text-2xl` with `font-variant-numeric: tabular-nums`, change versus the previous period with an arrow and the word "up" or "down" (never color alone), and an optional sparkline.
- Row 2: one wide chart (line or area over time, about two thirds width) and one narrower breakdown (bar chart or ranked list).
- Row 3: a table of 8–12 rows with a header, right-aligned numbers, status badges and a "View all" link.

## Charts

- Hand-build every chart as inline SVG. No chart libraries, no CDNs, no canvas.
- Use a `viewBox` and let the SVG scale to its container. Draw gridlines in `--color-border`, axis labels in `--color-muted` at `--text-xs`.
- Primary series in `--color-accent`; comparison series in `--color-muted` or a dashed line. At most 4 series per chart.
- Label axes and give units. Add a `<title>` and an `aria-label` that summarises the trend in a sentence.
- Bars start at zero. Prefer bar or line charts; avoid pies with more than 4 slices and never use 3D.

## Sample data

- Make data realistic and internally consistent: totals match the sum of parts, percentages add up, dates are sequential, trends have noise rather than perfect lines.
- Use plausible names, IDs and amounts with real-looking variety. No "Item 1, Item 2", no round numbers everywhere.

## Accessibility

- Landmarks: `nav` for the sidebar, `main` for content. Tables use `<th scope>` and a `<caption>` (visually hidden is fine).
- Status badges include text, not only color. Contrast meets 4.5:1 for text.
- Put any entrance animations in `motion.json`.

## When done

Describe the layout in two or three lines, list the metrics and what the sample data represents, and offer to wire in real data or add a filtered view.
