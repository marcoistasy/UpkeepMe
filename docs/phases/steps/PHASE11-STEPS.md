# Phase 11 steps: Proving and packaging

**Status:** To Do

This phase turns UpkeepMe into something other people can install, and proves all of it together.

How to use this file is explained under "Working through the steps" in `AGENTS.md`. Steps marked **Risk: High** can lose data or break the PC if they are wrong. Always send the check prompt after one of those.

## Rules for every step

1. Add no features. A problem found here gets a failing test and a fix.
2. Never commit a screenshot, list or export of the user's real apps.
3. Do one step at a time, in order. Do only the step you were asked for.
4. Write each test first and show it failing.
5. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
6. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
7. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 11a | UpkeepMe has its own icon, version number and an About page with credits. | To Do |
| 11b | The administrator helper cannot be swapped by another program. | To Do |
| 11c | One command makes a zip that runs without installing. | To Do |
| 11d | UpkeepMe can be installed in Program Files and removed again. | To Do |
| 11e | A new user understands what UpkeepMe does and how to start. | To Do |
| 11f | Every page looks right in light and dark, at every size. | To Do |
| 11g | Everything can be done without a mouse. | To Do |
| 11h | The whole code base has had a last check. | To Do |
| 11i | UpkeepMe has done its whole job on a real PC. | To Do |
| 11j | Version 1 is ready to share. | To Do |

## Step 11a: Icon, version and About

**Status:** To Do

**Functionality added:** UpkeepMe has its own icon, version number and an About page with credits.

**Risk:** Low

**Prompt:**

> Do step 11a only, from `docs/phases/steps/PHASE11-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read sections 1 and 4 of `docs/PLAN.md`, and `CREDITS.md`.
>
> 1. Add an icon of our own and version details to both programs. Never use the Mole, BCU or PatchCleanerPS name or logo as ours.
> 2. About lists the version, the licence, and every project in `CREDITS.md`, including PatchCleanerPS.
> 3. Ask me before adding a dependency for the icon.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 11b: The helper's folder

**Status:** To Do

**Functionality added:** The administrator helper cannot be swapped by another program.

**Risk:** High

**Prompt:**

> Do step 11b only, from `docs/phases/steps/PHASE11-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/apps/src/uninstall/real.rs` and `elevated_rules()`.
>
> 1. In a release build, start the helper only if its folder is inside Program Files. Otherwise every app uses Windows' own prompt, as `NeedsOwnPrompt` does now. Features that need the helper say "Install UpkeepMe to use this".
> 2. Debug builds may start it from anywhere.
> 3. Make both programs load Windows' own libraries only from the system folder. Look up `/DEPENDENTLOADFLAG` in Microsoft's documentation before using it.
> 4. Test the rule with pretend paths.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 11c: Portable zip

**Status:** To Do

**Functionality added:** One command makes a zip that runs without installing.

**Risk:** Low

**Prompt:**

> Do step 11c only, from `docs/phases/steps/PHASE11-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `scripts/ci.ps1`.
>
> 1. Add `scripts/package.ps1`. It runs the full checks, builds a release, and puts both programs, the licences and the README in a zip with the version in its name.
> 2. Find out whether the programs need Microsoft's Visual C++ Redistributable. If they do, say so in the README.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 11d: Installer

**Status:** To Do

**Functionality added:** UpkeepMe can be installed in Program Files and removed again.

**Risk:** High

**Prompt:**

> Do step 11d only, from `docs/phases/steps/PHASE11-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 11b and `scripts/package.ps1`.
>
> 1. First suggest one tool for making the installer, with its licence. Stop until I agree.
> 2. Install for all users in Program Files, with a Start menu shortcut and an uninstall entry. Removing it asks whether to keep settings, log and held installer files.
> 3. Held installer files must never be deleted without a clear question.
> 4. UpkeepMe must not offer to remove itself during a run.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 11e: README

**Status:** To Do

**Functionality added:** A new user understands what UpkeepMe does and how to start.

**Risk:** Low

**Prompt:**

> Do step 11e only, from `docs/phases/steps/PHASE11-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `docs/PLAN.md`, sections 1, 3, 4 and 7.
>
> 1. Write the README: what it does, what it never touches, how to install it, and how to get something back.
> 2. Say that it is not signed, so Windows SmartScreen may warn, and that it was not tested on Windows in other languages. Use screenshots of the demo only.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 11f: Every page once more

**Status:** To Do

**Functionality added:** Every page looks right in light and dark, at every size.

**Risk:** Low

**Prompt:**

> Do step 11f only, from `docs/phases/steps/PHASE11-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read section 8 of `docs/PLAN.md`.
>
> 1. Take demo screenshots of every page in light and dark, at 900 by 600 and 1180 by 760. Check clipped text, spacing, missing focus rings and faint text.
> 2. Fix what is wrong. Then ask me to look at the real app at 100, 150 and 200 percent scaling.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 11g: Keyboard and screen reader

**Status:** To Do

**Functionality added:** Everything can be done without a mouse.

**Risk:** Low

**Prompt:**

> Do step 11g only, from `docs/phases/steps/PHASE11-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Accessibility" in section 8 of `docs/PLAN.md`.
>
> 1. Go through every page with the keyboard only, in `keyboard_tests.rs`. Every control can be reached, used and left.
> 2. Every button that shows only an icon has a name for screen readers. Test that none is missing.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 11h: Phase 11 review

**Status:** To Do

**Functionality added:** The whole code base has had a last check.

**Risk:** Low

**Prompt:** use the prompts in `docs/phases/review/PHASE11-REVIEW.md`, one after the other, each in a new chat. This step is Done when every part there is Done.

## Step 11i: Everything together

**Status:** To Do

**Functionality added:** UpkeepMe has done its whole job on a real PC.

**Risk:** High

**First, you do this yourself:**

1. Do everything under "Before every test" in `docs/TESTING.md`.
2. Copy the files named in steps 5v, 6x and 10n to another drive again.
3. Install UpkeepMe with its installer, and ten different test apps.
4. Remove eight of them in one run. Remove the leftovers. Clean everything you would normally clean. Use every page.
5. Restart. Check that the other two test apps, your own programs and Windows itself work.
6. Remove UpkeepMe. Check that nothing of it is left that you did not choose to keep.
7. Do the same on your second PC, if you can. Then send the prompt below.

**Prompt:**

> Do step 11i only, from `docs/phases/steps/PHASE11-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file.
>
> 1. Here are my results: (paste them).
> 2. Put them in the results part of `docs/phases/review/PHASE11-REVIEW.md`, without app names. Fix each problem with a failing test first.
> 3. If anything outside the plan changed, do not set this step to Done. Tell me to test again.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 11j: Version 1

**Status:** To Do

**Functionality added:** Version 1 is ready to share.

**Risk:** Low

**Prompt:**

> Do step 11j only, from `docs/phases/steps/PHASE11-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `docs/PARITY.md`, `docs/PROGRESS.md` and every `docs/phases/review/PHASE*-REVIEW.md`.
>
> 1. List everything that is still open, in plain words. Ask me which of it must be fixed first.
> 2. When I agree, set the version to 1.0.0, run `scripts/package.ps1`, and set Phase 11 to Done. I publish it myself.
>
> Then finish the step as `AGENTS.md` says, and stop.
