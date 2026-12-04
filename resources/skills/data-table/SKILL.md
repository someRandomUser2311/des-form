---
name: data-table
title: Data table
description: Builds a sortable, filterable data table with empty, loading and error states.
category: Dashboard
icon: table-2
sketch: dash
project_types: [dashboard, prototype, app]
inputs:
  - What each row represents and the columns to show
  - Which columns sort and which filters matter
  - Row actions (view, edit, archive)
  - Sample data or a description of it
---

# Data table

Build a working data table view in `index.html`, `styles.css` and a plain `app.js` (no libraries).

## Before you start

- Read `DESIGN.md` and `tokens.css`.
- If the columns or the row type are unknown, ask once. If only a domain is given, choose 5–8 sensible columns and say which.
- Generate 25–60 rows of realistic, varied sample data in a JS array: mixed name lengths, real-looking dates, amounts with cents, a few edge cases (very long text, zero, missing optional value).

## Layout

- Page title with a row count ("Invoices · 48"), a primary action button on the right.
- Toolbar: a search input with a label, 1–3 filters (select or segmented control), and a "Clear filters" link when any filter is active.
- The table: header row, body rows 44–48px tall, hairline dividers in `--color-border`, numbers right-aligned in `font-variant-numeric: tabular-nums`, status as a badge with text.
- Footer: "Showing 1–20 of 48" and simple pagination, or a note that all rows are shown.

## Behaviour

- Sort: clicking a column header (a real `button` inside the `th`) toggles ascending and descending. Set `aria-sort` on the active `th` and show a direction arrow. Sort numbers and dates by value, not as text.
- Filter: search matches across text columns as the user types (debounce about 150ms). Filters combine with AND. Update the row count.
- Row actions: a menu button or 1–2 icon buttons with `aria-label`s, each at least 44×44px hit area.
- Optional: row selection with checkboxes and a bulk action bar.

## States (all required)

Add a small state switcher above the table (a labelled select: Data, Loading, Empty, No results, Error) so the user can preview each one.
- **Loading**: skeleton rows matching column widths, `aria-busy="true"` on the table region.
- **Empty**: no data yet; a short explanation and the primary action.
- **No results**: filters match nothing; say so and offer "Clear filters".
- **Error**: what went wrong in plain words and a "Try again" button; use `--color-danger` with an icon and text, not color alone.

## Accessibility

- `<table>` with `<caption>`, `<th scope="col">`, row headers where one column identifies the row.
- Announce result count changes through an `aria-live="polite"` region.
- On narrow screens, let the table scroll horizontally inside a focusable, labelled container.

## When done

Describe the columns, sorting and filters, explain the state switcher, and offer to adapt it to real data.
