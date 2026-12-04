---
title: Laws of UX
description: Apply Fitts, Hick, Jakob, Miller, proximity and Von Restorff to layout decisions.
icon: brain
order: 5
default: false
---

- **Fitts's law** (time to reach a target depends on its size and distance): make primary actions large (at least 44px tall, wider than secondary ones) and place them near where the user's attention or thumb already is. Put the primary button at the end of a form, close to the last field. On mobile, keep frequent actions in the bottom third. Screen edges and corners are easy to hit on desktop; use them for persistent navigation.
- **Hick's law** (decision time grows with the number of choices): limit primary navigation to 5–7 items, offer one primary call to action per view, and show 3 pricing tiers rather than 5. Break long choices into steps or groups, and progressively reveal advanced options.
- **Jakob's law** (users expect your interface to work like the ones they already know): keep conventions. Logo top-left links home, primary nav across the top or down the left, search with a magnifier icon, cart or account top-right, links look like links, checkboxes for multiple choices and radios for one. Innovate in content, not in basic controls.
- **Miller's law** (working memory holds a handful of items): chunk information. Group form fields into sections of 3–5, split long numbers (card numbers, codes) into groups, and keep lists scannable with headings every 5–9 items. Do not rely on users remembering information from a previous step; show it again.
- **Law of proximity** (things near each other look related): space within a group is clearly smaller than space between groups, roughly 1:2 or more (for example `--space-2` between a label and its input, `--space-5` between fields). Place labels closer to their own field than to the previous one.
- **Law of common region**: a shared background, border or card groups items. Use it when proximity alone is not enough, and do not nest more than two levels of boxes.
- **Von Restorff effect** (the item that differs is remembered): make exactly one thing stand out per view, usually the primary action or recommended plan, through color, size or weight. If everything is highlighted, nothing is.
- **Serial position effect**: people remember the first and last items best. Put the most important nav items and list items at the start and end.
- **Doherty threshold**: respond to input within about 400ms. Show immediate feedback (pressed state, skeleton, spinner) for anything slower.
- **Peak-end rule**: design the finish moment (confirmation, success screen) with care; it shapes how the whole flow is remembered.
- **Tesler's law** (complexity cannot be removed, only moved): absorb complexity in the system with smart defaults, autofill and sensible presets rather than pushing it onto the user.
