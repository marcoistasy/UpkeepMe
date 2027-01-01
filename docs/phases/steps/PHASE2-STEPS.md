# Phase 2 steps: Safety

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
| 2a | The app can identify, resolve, delete and recycle one file safely. | Done |
| 2b | Windows, Program Files, credentials and similar places can never be removed. | Done |
| 2c | Folders that the user excludes are never touched. | Done |
| 2d | There is one function that removes things, and it rechecks everything first. | Done |
| 2e | Every removal is written to a log. | Done |
| 2f | A leftover folder in Program Files can be recycled, but only when no app uses it. | Done |

## Step 2a: Windows file functions

**Status:** Done

**Functionality added:** The app can identify, resolve, delete and recycle one file safely.

**Risk:** High

**Prompt:**

> Do step 2a only, from `docs/phases/steps/PHASE2-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `lib/core/file_ops.ps1` and `lib/core/base.ps1` in `ref/mole`.
>
> 1. In `platform`, wrap: file identity, final path, deleting one entry by its handle, and moving one item to the Recycle Bin. These functions check no rules.
> 2. A link above the target is refused. A failed recycle never turns into a delete.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 2b: Protected paths

**Status:** Done

**Functionality added:** Windows, Program Files, credentials and similar places can never be removed.

**Risk:** High

**Prompt:**

> Do step 2b only, from `docs/phases/steps/PHASE2-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read rules 2 to 5 and 7 in section 7 of `docs/PLAN.md`; `Test-ProtectedPath` in `ref/mole/lib/core/base.ps1`.
>
> 1. In `safety`, port Mole's protected lists in full. Judge both the written path and the final one.
> 2. Give every rule one refused test and one similar allowed test.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 2c: Exclusions

**Status:** Done

**Functionality added:** Folders that the user excludes are never touched.

**Risk:** High

**Prompt:**

> Do step 2c only, from `docs/phases/steps/PHASE2-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read rule 10 in section 7 of `docs/PLAN.md`.
>
> 1. Add Mole's 16 default exclusions and the user's own file. If the file cannot be read, nothing may be deleted.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 2d: The one door

**Status:** Done

**Functionality added:** There is one function that removes things, and it rechecks everything first.

**Risk:** High

**Prompt:**

> Do step 2d only, from `docs/phases/steps/PHASE2-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read rules 1, 6, 8, 9, 11 and 12 in section 7 of `docs/PLAN.md`.
>
> 1. Build `remove_item`. Walk without entering links, check every entry, then remove from deepest to shallowest. Keep anything that changed since the walk.
> 2. Add a test that fails if any other crate deletes something.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 2e: Operation log

**Status:** Done

**Functionality added:** Every removal is written to a log.

**Risk:** Low

**Prompt:**

> Do step 2e only, from `docs/phases/steps/PHASE2-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read rule 13 in section 7 of `docs/PLAN.md`.
>
> 1. Write one line for each removal, with Mole's escaping and 5 MB rotation. A failed log never fails a removal.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 2f: Program folders

**Status:** Done

**Functionality added:** A leftover folder in Program Files can be recycled, but only when no app uses it.

**Risk:** High

**Prompt:**

> Do step 2f only, from `docs/phases/steps/PHASE2-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read the first exception in section 7 of `docs/PLAN.md`; `Test-MoleLeftoverOwnership` in `ref/mole/bin/uninstall.ps1`.
>
> 1. Add a permission type that only the ownership check can create. Use it for one recycle, and repeat the check just before.
>
> Then finish the step as `AGENTS.md` says, and stop.
