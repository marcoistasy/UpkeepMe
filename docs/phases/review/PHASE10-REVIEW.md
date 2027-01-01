# Phase 10 review: Unused Windows Installer files

**Status:** To Do

## How to review

- Use a **new chat** for every part. The chat that wrote the code must not review it.
- Assume the code is wrong until a test proves otherwise. Do not trust comments or `docs/PROGRESS.md`.
- Add no features. Never weaken a rule, and never change what an existing test expects. If a test looks wrong, stop and ask.
- Never touch anything real on this PC.
- Write results under "Results", in at most 15 lines for each part. Then set that part to Done, run `.\scripts\ci.ps1`, commit, and stop.

## Parts

### Part 1: Rules and tests, steps 10a to 10c

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE10-REVIEW.md`. Do part 1 only.
>
> 1. Open steps 10a to 10c in `docs/phases/steps/PHASE10-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 2: Rules and tests, steps 10d to 10f

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE10-REVIEW.md`. Do part 2 only.
>
> 1. Open steps 10d to 10f in `docs/phases/steps/PHASE10-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 3: Rules and tests, steps 10g to 10i

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE10-REVIEW.md`. Do part 3 only.
>
> 1. Open steps 10g to 10i in `docs/phases/steps/PHASE10-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 4: Rules and tests, steps 10j to 10l

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE10-REVIEW.md`. Do part 4 only.
>
> 1. Open steps 10j to 10l in `docs/phases/steps/PHASE10-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 5: Break the rules (1 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE10-REVIEW.md`. Do part 5 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - A failed product list offers nothing
> - A failed patch list offers nothing
> - A failed registry list offers nothing
> - A match by file name alone keeps the file
>
> At the end, `git status` must show no broken code left.

### Part 6: Break the rules (2 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE10-REVIEW.md`. Do part 6 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - A superseded patch keeps its file
> - A file without a saved record is not moved
> - The permission works for one file and one move
> - Put back never overwrites
> - The helper repeats the whole check before a move
>
> At the end, `git status` must show no broken code left.

### Part 7: Try to break it

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE10-REVIEW.md`. Do part 7 only.
>
> Write a test for each case below, with fakes or a temporary folder. Each must end well: a clear message, nothing lost, no crash, no freeze.
>
> - A file that becomes used between the check and the move
> - The holding folder is a link
> - The holding folder is on a full drive
> - Two files with the same name in different cases
> - An `.msp` that targets ten products, one of them installed
> - A file name such as `..\x.msi`
> - The PC loses power between the record and the move
> - An installation that starts during the check
>
> Add two cases of your own. Commit each failing test together with its fix.

### Part 8: Only the allowed doors

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE10-REVIEW.md`. Do part 8 only.
>
> Search all code that is not a test. For each line below, list every place you find, with file and line.
>
> - Paths below `C:\Windows\Installer`: only in the one check and the one move
> - Any copy followed by a delete: none
> - `Win32_Product`: none
> - Use of the permission type: only for the move and the return
>
> A place that is not allowed is a fault. Stop and tell me before you fix it.

### Part 9: Finish

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE10-REVIEW.md`. Do part 9 only.
>
> 1. Run `.\scripts\ci.ps1` three times without switches. Write down all three results, also a failed one. Do not raise a time limit to make a test pass.
> 2. Check each "Done when" line of this phase in `docs/PLAN.md`. Say which are met and which are not.
> 3. List what could not be tested, and why.
> 4. Set the status of the review here and of the review step to Done if every part is Done. Then stop.

## Results

Nothing yet.
