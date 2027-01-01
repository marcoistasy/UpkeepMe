# Phase 0 steps: Setup

**Status:** Done

Everything here is done and approved. The prompts are short versions, kept as a record.

## Rules for every step

1. Do one step at a time, in order. Do only the step you were asked for.
2. Write each test first and show it failing.
3. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
4. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
5. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 0a | There is a project that builds and opens an empty window. | Done |
| 0b | One command checks everything. The licences and credits are in place. | Done |

## Step 0a: Workspace

**Status:** Done

**Functionality added:** There is a project that builds and opens an empty window.

**Risk:** Low

**Prompt:**

> Do step 0a only, from `docs/phases/steps/PHASE0-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read section 6 of `docs/PLAN.md`.
>
> 1. Make the workspace with the seven crates in section 6, and the "may depend on" rules from its table.
> 2. Open an empty Slint window from the `app` crate. Use the pinned Slint version and the edition in `slint-project.json`.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 0b: Checks, licences and records

**Status:** Done

**Functionality added:** One command checks everything. The licences and credits are in place.

**Risk:** Low

**Prompt:**

> Do step 0b only, from `docs/phases/steps/PHASE0-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read sections 1 and 4 of `docs/PLAN.md`.
>
> 1. Add `scripts/ci.ps1`: format, lint with warnings as errors, then all tests. It stops at the first failure.
> 2. Add the licence files and `CREDITS.md` for BCU, Mole, Chivo and Slint.
> 3. Add `docs/PROGRESS.md`, and `docs/PARITY.md` with one row for every feature in section 4.
>
> Then finish the step as `AGENTS.md` says, and stop.
