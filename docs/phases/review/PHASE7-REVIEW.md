# Phase 7 review: Storage

**Status:** To Do

## How to review

- Use a **new chat** for every part. The chat that wrote the code must not review it.
- Assume the code is wrong until a test proves otherwise. Do not trust comments or `docs/PROGRESS.md`.
- Add no features. Never weaken a rule, and never change what an existing test expects. If a test looks wrong, stop and ask.
- Never touch anything real on this PC.
- Write results under "Results", in at most 15 lines for each part. Then set that part to Done, run `.\scripts\ci.ps1`, commit, and stop.

## Parts

### Part 1: Rules and tests, steps 7a to 7c

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE7-REVIEW.md`. Do part 1 only.
>
> 1. Open steps 7a to 7c in `docs/phases/steps/PHASE7-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 2: Rules and tests, steps 7g to 7j

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE7-REVIEW.md`. Do part 2 only.
>
> 1. Open steps 7g to 7j in `docs/phases/steps/PHASE7-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 3: Rules and tests, steps 7g to 7j

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE7-REVIEW.md`. Do part 3 only.
>
> 1. Open steps 7g to 7j in `docs/phases/steps/PHASE7-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 4: Break the rules (1 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE7-REVIEW.md`. Do part 4 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - A file with two names counts once
> - A link is never entered
> - A result of an older scan is dropped
> - An unreadable folder makes the total incomplete
>
> At the end, `git status` must show no broken code left.

### Part 5: Break the rules (2 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE7-REVIEW.md`. Do part 5 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - Windows and Program Files cannot be ticked
> - The Documents folder itself cannot be ticked
> - A failed recycle keeps the file
> - A file inside a ticked folder is not counted twice
>
> At the end, `git status` must show no broken code left.

### Part 6: Try to break it

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE7-REVIEW.md`. Do part 6 only.
>
> Write a test for each case below, with fakes or a temporary folder. Each must end well: a clear message, nothing lost, no crash, no freeze.
>
> - A folder that contains itself through a junction
> - A drive that is removed during the scan
> - A path longer than 260 characters
> - A folder with 200,000 files
> - A file that grows during the scan
> - A name with letters that Windows does not allow in Explorer
> - A OneDrive file that is only online: it must not be downloaded
> - Stop pressed twice
>
> Add two cases of your own. Commit each failing test together with its fix.

### Part 7: Only the allowed doors

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE7-REVIEW.md`. Do part 7 only.
>
> Search all code that is not a test. For each line below, list every place you find, with file and line.
>
> - A file's contents opened during a scan: never
> - Explorer started: only with one checked path
> - `recycle(` outside `safety`: none
> - Results sent to the window more than 10 times a second: never
>
> A place that is not allowed is a fault. Stop and tell me before you fix it.

### Part 8: Finish

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE7-REVIEW.md`. Do part 8 only.
>
> 1. Run `.\scripts\ci.ps1` three times without switches. Write down all three results, also a failed one. Do not raise a time limit to make a test pass.
> 2. Check each "Done when" line of this phase in `docs/PLAN.md`. Say which are met and which are not.
> 3. List what could not be tested, and why.
> 4. Set the status of the review here and of the review step to Done if every part is Done. Then stop.

## Results

Nothing yet.
