---
title: Form validation
description: Labels, required fields, inline error timing, helpful messages and autocomplete.
icon: text-cursor-input
order: 7
default: false
---

- Every field has a visible `<label>` above it, tied with `for`/`id`. Placeholders show an example format only, never the label.
- Mark required fields with "(required)" or mark optional fields with "(optional)", whichever is rarer; say which convention is used at the top of long forms. Do not rely on a red asterisk alone.
- Ask only for what is needed. Every extra field lowers completion.
- Use the right `type` (`email`, `tel`, `url`, `number` only for quantities), `inputmode` for numeric codes, and `autocomplete` values (`name`, `given-name`, `email`, `tel`, `street-address`, `postal-code`, `country-name`, `organization`, `username`, `new-password`, `current-password`, `one-time-code`, `cc-number`, `bday`).
- Validation timing: validate a field when it loses focus (on blur), not while the user is still typing. Once a field shows an error, re-check on each input and clear the error as soon as it becomes valid. Validate everything again on submit.
- Do not show errors on untouched fields when the page loads or when the user tabs past an empty field the first time.
- Error messages appear directly under the field, in text plus an icon, using `--color-danger`. Link them with `aria-describedby` and set `aria-invalid="true"` on the field.
- Messages say what to do, in plain words: "Enter a date like 14/03/2026", "Password needs at least 12 characters". Never "Invalid input" or error codes. Do not blame the user.
- On submit with errors, show a summary at the top listing each error as a link to its field, move focus to the summary (or the first invalid field), and keep everything the user typed.
- Hints that prevent errors (format, length, password rules) appear below the label before the user types, not only after a mistake.
- Be lenient with input: accept spaces and dashes in phone and card numbers, trim whitespace, accept any letter case in emails and codes.
- Field width hints at expected length: short for postal codes and CVC, full width for addresses.
- One column layout for most forms. Group related fields with `fieldset` and `legend`; radios and checkboxes always sit inside a fieldset.
- Fields and buttons are at least 44px tall. The submit button says what happens ("Create account", "Pay 48.00"), and shows a pending state while working; disable double submits, not the button before the form is valid.
- Success is confirmed clearly, with what happens next.
