---
title: Animation discipline
description: When motion helps, how long it lasts and how to keep it smooth and optional.
icon: move
order: 6
default: false
---

- Animate only when it helps: to show where something came from or went, to confirm an action, to direct attention to a change, or to show a relationship between states. If removing the animation loses no meaning, keep it subtle or remove it.
- Put entrance and scroll animations in `motion.json`; Kiln compiles it. Do not write keyframes, animation CSS or animation JavaScript in pages. Simple hover and focus transitions on color, opacity or transform in CSS are fine.
- Durations: 150–250ms for small UI feedback (hover, press, toggles), 250–400ms for elements entering or leaving, up to 500ms for large panels or page-level transitions. Nothing in the interface should take longer than about 500ms.
- Animate only `transform` and `opacity`. Never animate width, height, top, left, margin or box-shadow on large areas; they cause layout work and jank.
- Easing: ease-out (decelerate) for elements entering, ease-in (accelerate) for elements leaving, ease-in-out for elements moving on screen. Avoid linear for UI motion; reserve springy overshoot for small playful moments.
- Distances are small: entrances move 8–24px, not across the screen. Scale from 0.96–0.98, not from 0.
- Stagger lists by 30–60ms per item, and keep the whole sequence under 1 second total. Cap staggered groups at about 8 items; the rest appear together.
- Scroll-triggered reveals fire once, when about 20% of the element is visible, and never hide content that is needed to understand the page if motion fails.
- Never animate text the user is trying to read, and never loop animations in the reading area. Decorative loops pause on hover and stop after a few cycles.
- Respect `prefers-reduced-motion: reduce`: replace movement with a simple fade or no animation. Every entry in `motion.json` must have a reduced-motion behaviour.
- No flashing more than three times per second.
- Keep motion consistent: the same kind of element uses the same duration and easing everywhere.
