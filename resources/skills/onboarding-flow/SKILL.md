---
name: onboarding-flow
title: Onboarding flow
description: Builds a clickable multi-step onboarding flow with progress, inline validation and a finish screen.
category: Prototype
icon: footprints
sketch: mobile
project_types: [prototype, mobile, app]
inputs:
  - The product and what a new user must set up
  - The steps and the information each one collects
  - Phone-sized or desktop-sized
  - What happens at the end
---

# Onboarding flow

Build a working, clickable onboarding prototype in `index.html`, `styles.css` and a small plain `app.js` (no frameworks, no libraries).

## Before you start

- Read `DESIGN.md` and `tokens.css`.
- If the steps are not given, ask once: "What does a new user need to set up, and what should they be able to do when they finish?" If the user only names the product, propose 3–5 steps (welcome, account, preferences, invite or connect, done) and build them.
- Keep onboarding short: aim for 3–5 steps and ask only for what is needed to get started.

## Structure

- One `<form>` or container with each step as a `<section data-step>`. Only the current step is visible; use the `hidden` attribute to hide the rest.
- A progress indicator at the top: "Step 2 of 4" as text plus a bar or dots. Mark the current step with `aria-current="step"`.
- Each step has a heading, one sentence on why this is asked, the fields, and a footer with "Back" (secondary) and "Continue" (primary). The first step has no Back.
- Optional steps offer a "Skip for now" link.
- A finish screen that confirms what was set up and gives one clear next action.
- Default to a phone frame of 390×844px centred on the page; use a 560px wide card for desktop.

## Behaviour (small plain JS)

- Continue validates the current step's fields. Validate a field on blur and again on submit; clear the error as soon as it becomes valid.
- Show errors inline under the field, linked with `aria-describedby`, and set `aria-invalid="true"`. Messages say how to fix it ("Enter an email like name@company.com").
- On a failed Continue, move focus to the first invalid field. On step change, move focus to the new step's heading (`tabindex="-1"`).
- Keep entered values when going back. Enter submits the current step.
- Keep the script under about 120 lines and readable.

## Fields

- Every input has a visible `<label>`. Use correct `type`, `autocomplete` and `inputmode` attributes.
- Mark required fields; mark optional ones with "(optional)".
- Tap targets at least 44px tall; inputs use `--radius-sm` or `--radius-md` and `--color-border`.

## Motion

- Step transitions and the finish moment go in `motion.json`, not CSS or JS.

## When done

List the steps and what each collects, explain how to try the validation, and mention anything you assumed.
