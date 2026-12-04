---
title: Accessibility baseline
description: Focus, labels, landmarks, targets, headings and reduced motion.
icon: accessibility
order: 3
default: true
---

- Use semantic HTML first: `button` for actions, `a href` for navigation, `label` for inputs, `table` for tabular data, lists for lists. Do not put click handlers on `div`s.
- Landmarks: one `header`, one `nav` per navigation region (with `aria-label` if more than one), one `main`, and a `footer`. Set `lang` on `<html>`.
- Exactly one `h1` per page. Headings go in order (h1, h2, h3) without skipping levels; choose the level by structure and style it with CSS.
- Every form control has a visible `<label>` tied with `for`/`id`. Placeholder text is not a label.
- Images that carry meaning get `alt` text describing their purpose. Decorative images get `alt=""`; decorative inline SVG gets `aria-hidden="true"`. Meaningful inline SVG gets `role="img"` and a `<title>` or `aria-label`.
- Icon-only buttons need an accessible name (`aria-label` or visually hidden text).
- Focus: never remove outlines without a replacement. Use `:focus-visible` with a ring at least 2px thick and 3:1 contrast against the background, offset 2px from the element.
- Keyboard: every interactive element is reachable with Tab in a logical order and works with Enter or Space. No `tabindex` above 0. Menus and dialogs close with Escape and return focus to their trigger.
- Tap targets are at least 44×44px, with at least 8px between adjacent targets.
- Text resizes to 200% without loss of content; use rem units for type and avoid fixed heights on text containers.
- Provide a "Skip to content" link as the first focusable element on pages with navigation.
- Dynamic updates (results counts, form errors, toasts) are announced through an `aria-live="polite"` region or a `role="alert"` for errors.
- Respect reduced motion: anything defined in `motion.json` is disabled or reduced under `prefers-reduced-motion: reduce`. Never autoplay motion longer than 5 seconds without a pause control.
- Do not convey information by color, shape or position alone.
- Links make sense out of context: "Read the pricing FAQ", not "Click here".
