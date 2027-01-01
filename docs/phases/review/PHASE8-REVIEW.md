# Phase 8 review: Tune-up, Startup and Status

**Status:** To Do

## How to review

- Use a **new chat** for every part. The chat that wrote the code must not review it.
- Assume the code is wrong until a test proves otherwise. Do not trust comments or `docs/PROGRESS.md`.
- Add no features. Never weaken a rule, and never change what an existing test expects. If a test looks wrong, stop and ask.
- Never touch anything real on this PC.
- Write results under "Results", in at most 15 lines for each part. Then set that part to Done, run `.\scripts\ci.ps1`, commit, and stop.

## Parts

### Part 1: Rules and tests, steps 8a to 8c

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 1 only.
>
> 1. Open steps 8a to 8c in `docs/phases/steps/PHASE8-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 2: Rules and tests, steps 8d to 8f

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 2 only.
>
> 1. Open steps 8d to 8f in `docs/phases/steps/PHASE8-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 3: Rules and tests, steps 8g to 8i

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 3 only.
>
> 1. Open steps 8g to 8i in `docs/phases/steps/PHASE8-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 4: Rules and tests, steps 8j to 8l

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 4 only.
>
> 1. Open steps 8j to 8l in `docs/phases/steps/PHASE8-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 5: Rules and tests, steps 8m to 8o

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 5 only.
>
> 1. Open steps 8m to 8o in `docs/phases/steps/PHASE8-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 6: Rules and tests, steps 8p to 8q

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 6 only.
>
> 1. Open steps 8p to 8q in `docs/phases/steps/PHASE8-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 7: Break the rules (1 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 7 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - Unknown power counts as battery
> - A drive with a warning is not optimised
> - A log without a finished pass proves nothing
> - An incomplete update list is not "no updates"
>
> At the end, `git status` must show no broken code left.

### Part 8: Break the rules (2 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 8 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - Switching off never changes the Run value
> - Undo restores the old start type of a service
> - The helper refuses an item that does not exist
> - A failed reading is not 0
> - Readings stop when the window is minimised
>
> At the end, `git status` must show no broken code left.

### Part 9: Try to break it

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 9 only.
>
> Write a test for each case below, with fakes or a temporary folder. Each must end well: a clear message, nothing lost, no crash, no freeze.
>
> - Two startup items with the same name
> - A Run value with an empty command
> - A task whose file is damaged
> - A service that another service needs
> - A network counter that starts again at 0
> - A PC that slept for an hour between two readings
> - A PC with two batteries, one unknown
> - A processor at 100 percent for a minute
>
> Add two cases of your own. Commit each failing test together with its fix.

### Part 10: Only the allowed doors

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 10 only.
>
> Search all code that is not a test. For each line below, list every place you find, with file and line.
>
> - Writes to `StartupApproved`: only in the one function in `safety`
> - Deleting a task, service or Run value: never
> - Winsock, search index, icon, font or Store resets: none
> - `sfc`, `ipconfig`, `netsh`: only as fixed commands through `tool_run.rs`
>
> A place that is not allowed is a fault. Stop and tell me before you fix it.

### Part 11: Finish

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE8-REVIEW.md`. Do part 11 only.
>
> 1. Run `.\scripts\ci.ps1` three times without switches. Write down all three results, also a failed one. Do not raise a time limit to make a test pass.
> 2. Check each "Done when" line of this phase in `docs/PLAN.md`. Say which are met and which are not.
> 3. List what could not be tested, and why.
> 4. Set the status of the review here and of the review step to Done if every part is Done. Then stop.

## Results

Nothing yet.
