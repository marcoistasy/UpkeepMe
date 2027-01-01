# Phase 1 steps: The whole GUI in demo mode

**Status:** Done

Everything here is done, and the user approved the screenshots. The prompts are short versions, kept as a record.

## Rules for every step

1. Do one step at a time, in order. Do only the step you were asked for.
2. Write each test first and show it failing.
3. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
4. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
5. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 1a | Buttons, tick boxes, menus and the other controls exist in light and dark. | Done |
| 1b | One page shows every control in every state. | Done |
| 1c | The window has its sidebar, pages and the tray along the bottom. | Done |
| 1d | A list of 1,000 invented apps can be searched, sorted, filtered and ticked. | Done |
| 1e | The user sees everything that was ticked before anything runs. | Done |
| 1f | An invented run plays, with a failure and a stuck app, and ends in a summary. | Done |
| 1g | The Apps list works fully from the keyboard. | Done |
| 1h | The Clean and Storage pages work with invented data. | Done |
| 1i | Every page in the sidebar works with invented data. | Done |

## Step 1a: Theme and controls

**Status:** Done

**Functionality added:** Buttons, tick boxes, menus and the other controls exist in light and dark.

**Risk:** Low

**Prompt:**

> Do step 1a only, from `docs/phases/steps/PHASE1-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read section 8 of `docs/PLAN.md`, and `ref/slint-docs`.
>
> 1. Put every colour, size, font and spacing step in one theme file.
> 2. Build the base controls: button, tick box with a partial state, switch, search field, row, label, menu, tooltip, tabs, sheet, side panel, progress line and line chart.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 1b: Gallery

**Status:** Done

**Functionality added:** One page shows every control in every state.

**Risk:** Low

**Prompt:**

> Do step 1b only, from `docs/phases/steps/PHASE1-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read section 8 of `docs/PLAN.md`.
>
> 1. Build a gallery page with every control in every state. Check it in light and dark.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 1c: Frame, sidebar and tray

**Status:** Done

**Functionality added:** The window has its sidebar, pages and the tray along the bottom.

**Risk:** Low

**Prompt:**

> Do step 1c only, from `docs/phases/steps/PHASE1-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Window" and "The tray, Review and Run" in section 8 of `docs/PLAN.md`.
>
> 1. Build the frame, the sidebar and the tray. Below 1000 wide the sidebar shrinks to icons.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 1d: Apps page

**Status:** Done

**Functionality added:** A list of 1,000 invented apps can be searched, sorted, filtered and ticked.

**Risk:** Low

**Prompt:**

> Do step 1d only, from `docs/phases/steps/PHASE1-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Apps" in section 8 of `docs/PLAN.md`.
>
> 1. Build the Apps page with invented apps. Selection follows the app, never the row number.
> 2. Search must answer within 50 ms with 1,000 apps.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 1e: Review sheet

**Status:** Done

**Functionality added:** The user sees everything that was ticked before anything runs.

**Risk:** Low

**Prompt:**

> Do step 1e only, from `docs/phases/steps/PHASE1-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "The tray, Review and Run" in section 8 of `docs/PLAN.md`.
>
> 1. Build the Review sheet from the tray, with one section for each way of removing.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 1f: Run view and Finished screen

**Status:** Done

**Functionality added:** An invented run plays, with a failure and a stuck app, and ends in a summary.

**Risk:** Low

**Prompt:**

> Do step 1f only, from `docs/phases/steps/PHASE1-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "The tray, Review and Run" in section 8 of `docs/PLAN.md`.
>
> 1. Build the Run view and the Finished screen with a scripted demo run.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 1g: Keyboard control

**Status:** Done

**Functionality added:** The Apps list works fully from the keyboard.

**Risk:** Low

**Prompt:**

> Do step 1g only, from `docs/phases/steps/PHASE1-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Accessibility" in section 8 of `docs/PLAN.md`.
>
> 1. Make the list one Tab stop. Add the arrow, Page, Home, End, Space, Shift and Enter keys.
> 2. Test each key with real key events in `crates/app/src/keyboard_tests.rs`.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 1h: Clean and Storage pages

**Status:** Done

**Functionality added:** The Clean and Storage pages work with invented data.

**Risk:** Low

**Prompt:**

> Do step 1h only, from `docs/phases/steps/PHASE1-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Clean" and "Storage" in section 8 of `docs/PLAN.md`.
>
> 1. Build both pages from the existing controls, with all seven states.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 1i: Home, Tune-up, Startup, Activity and Settings

**Status:** Done

**Functionality added:** Every page in the sidebar works with invented data.

**Risk:** Low

**Prompt:**

> Do step 1i only, from `docs/phases/steps/PHASE1-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Pages" in section 8 of `docs/PLAN.md`.
>
> 1. Build the five pages from the existing controls, with all seven states where they scan.
>
> Then finish the step as `AGENTS.md` says, and stop.
