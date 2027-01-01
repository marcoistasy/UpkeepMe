# Phase 4 review: Uninstalling

**Status:** To Do

## How to review

- Use a new **subagent** for every part, one at a time. The chat or subagent that wrote the code must not review it.
- Assume the code is wrong until a test proves otherwise. Do not trust comments or `docs/PROGRESS.md`.
- For parts 1 to 4, the rules at the top of PHASE4-STEPS.md, and every line under "Good to know" that says what the code must do, are rules too.
- Add no features. Never weaken a rule, and never change what an existing test expects. If a test looks wrong, stop and ask.
- Never touch anything real on this PC.
- Write results under "Results", in at most 15 lines for each part. Then set that part to Done, run `.\scripts\ci.ps1`, commit, and stop.

## Parts

### Part 1: Rules and tests, steps 4a to 4c

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 1 only.
>
> 1. Open steps 4a to 4c in `docs/phases/steps/PHASE4-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 2: Rules and tests, steps 4d to 4f

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 2 only.
>
> 1. Open steps 4d to 4f in `docs/phases/steps/PHASE4-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 3: Rules and tests, steps 4g-1 to 4g-3

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 3 only.
>
> 1. Open steps 4g-1 to 4g-3 in `docs/phases/steps/PHASE4-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 4: Rules and tests, steps 4g-4 to 4g-6

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 4 only.
>
> 1. Open steps 4g-4 to 4g-6 in `docs/phases/steps/PHASE4-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 5: Break the rules (1 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 5 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - An app whose entry cannot be read is not called gone
> - A command that changed since Review is not run
> - A late click on Skip or End does not reach the next app
> - Stop starts no other app
>
> At the end, `git status` must show no broken code left.

### Part 6: Break the rules (2 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 6 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - The helper refuses a command that differs from its own
> - Steam is never started as administrator
> - An app refused in Review is not in the run
> - No run starts while `Feature::Uninstall` is off
> - `--try` with `--demo` is refused
>
> At the end, `git status` must show no broken code left.

### Part 7: Try to break it

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 7 only.
>
> Write a test for each case below, with fakes or a temporary folder. Each must end well: a clear message, nothing lost, no crash, no freeze.
>
> - An app name of 10,000 characters, and one written from right to left
> - An uninstall command with quotes in the wrong place
> - An uninstaller that starts a second one and ends
> - The entry comes back after it was gone
> - The same app ticked twice through two registry entries
> - A new scan while Review is open
> - The window closed while Windows' prompt is open
> - A log file that cannot be written
>
> Add two cases of your own. Commit each failing test together with its fix.

### Part 8: Only the allowed doors

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 8 only.
>
> Search all code that is not a test. For each line below, list every place you find, with file and line.
>
> - `Command::new`, `CreateProcess`, `ShellExecute`, `runas`: only in `process_family.rs` and `elevation.rs`
> - `RemovePackage`: only in `store_removal.rs`
> - `ThisPc::new` and `ThisPc::for_window` in `crates/app`: only in `real_apps.rs`
> - Any way from a `demo_` file to a real one: none
>
> A place that is not allowed is a fault. Stop and tell me before you fix it.

### Part 9: Finish

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 9 only.
>
> 1. Run `.\scripts\ci.ps1` three times without switches. Write down all three results, also a failed one. Do not raise a time limit to make a test pass.
> 2. Check each "Done when" line of this phase in `docs/PLAN.md`. Say which are met and which are not.
> 3. List what could not be tested, and why.
> 4. Set the status of the review here and of the review step to Done if every part is Done. Then stop.

## Results

Nothing yet.
