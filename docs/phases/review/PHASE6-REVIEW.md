# Phase 6 review: Clean, Projects and Installers

**Status:** To Do

## How to review

- Use a **new chat** for every part. The chat that wrote the code must not review it.
- Assume the code is wrong until a test proves otherwise. Do not trust comments or `docs/PROGRESS.md`.
- Add no features. Never weaken a rule, and never change what an existing test expects. If a test looks wrong, stop and ask.
- Never touch anything real on this PC.
- Write results under "Results", in at most 15 lines for each part. Then set that part to Done, run `.\scripts\ci.ps1`, commit, and stop.

## Parts

### Part 1: Rules and tests, steps 6a to 6c

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 1 only.
>
> 1. Open steps 6a to 6c in `docs/phases/steps/PHASE6-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 2: Rules and tests, steps 6d to 6f

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 2 only.
>
> 1. Open steps 6d to 6f in `docs/phases/steps/PHASE6-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 3: Rules and tests, steps 6g to 6i

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 3 only.
>
> 1. Open steps 6g to 6i in `docs/phases/steps/PHASE6-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 4: Rules and tests, steps 6j to 6l

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 4 only.
>
> 1. Open steps 6j to 6l in `docs/phases/steps/PHASE6-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 5: Rules and tests, steps 6m to 6o

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 5 only.
>
> 1. Open steps 6m to 6o in `docs/phases/steps/PHASE6-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 6: Rules and tests, steps 6s to 6v

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 6 only.
>
> 1. Open steps 6s to 6v in `docs/phases/steps/PHASE6-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 7: Rules and tests, steps 6s to 6v

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 7 only.
>
> 1. Open steps 6s to 6v in `docs/phases/steps/PHASE6-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 8: Break the rules (1 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 8 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - An unreadable list of programs counts as running
> - A lock file that is held keeps the cache
> - A file newer than the limit stays
> - No row points at cookies, logins or history
>
> At the end, `git status` must show no broken code left.

### Part 9: Break the rules (2 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 9 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - A tool that failed is not replaced by deleting
> - A script is never started
> - `target` without `Cargo.toml` or `pom.xml` is not offered
> - A folder tracked by Git is kept
> - The helper refuses a name that is not in the table
>
> At the end, `git status` must show no broken code left.

### Part 10: Try to break it

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 10 only.
>
> Write a test for each case below, with fakes or a temporary folder. Each must end well: a clear message, nothing lost, no crash, no freeze.
>
> - A browser that starts between the scan and the clean
> - A cache folder that is a junction
> - A temp file that is open
> - A profile folder with 129 profiles
> - A project inside another project
> - A `node_modules` with very long paths
> - An `.exe` renamed to `.msi`
> - An exclusion that covers half of a cache
>
> Add two cases of your own. Commit each failing test together with its fix.

### Part 11: Only the allowed doors

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 11 only.
>
> Search all code that is not a test. For each line below, list every place you find, with file and line.
>
> - `remove_item` in `crates/care`: always with a row of the table
> - `DeletePermanently`: only for caches and projects
> - `tool_run`: only from `crates/care/src/tools.rs`
> - Text from the UI used as a path: none
>
> A place that is not allowed is a fault. Stop and tell me before you fix it.

### Part 12: Finish

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE6-REVIEW.md`. Do part 12 only.
>
> 1. Run `.\scripts\ci.ps1` three times without switches. Write down all three results, also a failed one. Do not raise a time limit to make a test pass.
> 2. Check each "Done when" line of this phase in `docs/PLAN.md`. Say which are met and which are not.
> 3. List what could not be tested, and why.
> 4. Set the status of the review here and of the review step to Done if every part is Done. Then stop.

## Results

Nothing yet.
