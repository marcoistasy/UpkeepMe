# Phase 11 review: Proving and packaging

**Status:** To Do

## How to review

- Use a **new chat** for every part. The chat that wrote the code must not review it.
- Assume the code is wrong until a test proves otherwise. Do not trust comments or `docs/PROGRESS.md`.
- Add no features. Never weaken a rule, and never change what an existing test expects. If a test looks wrong, stop and ask.
- Never touch anything real on this PC.
- Write results under "Results", in at most 15 lines for each part. Then set that part to Done, run `.\scripts\ci.ps1`, commit, and stop.

## Parts

### Part 1: Rules and tests, steps 11d to 11g

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE11-REVIEW.md`. Do part 1 only.
>
> 1. Open steps 11d to 11g in `docs/phases/steps/PHASE11-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 2: Rules and tests, steps 11d to 11g

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE11-REVIEW.md`. Do part 2 only.
>
> 1. Open steps 11d to 11g in `docs/phases/steps/PHASE11-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 3: Break the rules (1 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE11-REVIEW.md`. Do part 3 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - The helper does not start outside Program Files in a release build
> - Held installer files are not deleted without a question
>
> At the end, `git status` must show no broken code left.

### Part 4: Break the rules (2 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE11-REVIEW.md`. Do part 4 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - Each of the thirteen rules in section 7 of `docs/PLAN.md`: break four of them, one from each group of three
>
> At the end, `git status` must show no broken code left.

### Part 5: Try to break it

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE11-REVIEW.md`. Do part 5 only.
>
> Write a test for each case below, with fakes or a temporary folder. Each must end well: a clear message, nothing lost, no crash, no freeze.
>
> - UpkeepMe installed while an older version runs
> - The app started twice
> - The app started from a network folder
> - A standard user who types another user's administrator password
> - Windows at 200 percent scaling and 900 by 600
> - High contrast mode
> - A PC with no internet
> - A PC with 1,000 apps
>
> Add two cases of your own. Commit each failing test together with its fix.

### Part 6: Only the allowed doors

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE11-REVIEW.md`. Do part 6 only.
>
> Search all code that is not a test. For each line below, list every place you find, with file and line.
>
> - Every file writer, program start and registry change in the whole code base: each is in the one-door or one-starter test
> - `unsafe` outside `platform`: none
> - `unwrap`, `expect` or `panic` outside tests and start-up: none
> - Names of real apps of the user in the repo: none
>
> A place that is not allowed is a fault. Stop and tell me before you fix it.

### Part 7: Finish

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE11-REVIEW.md`. Do part 7 only.
>
> 1. Run `.\scripts\ci.ps1` three times without switches. Write down all three results, also a failed one. Do not raise a time limit to make a test pass.
> 2. Check each "Done when" line of this phase in `docs/PLAN.md`. Say which are met and which are not.
> 3. List what could not be tested, and why.
> 4. Set the status of the review here and of the review step to Done if every part is Done. Then stop.

## Results

Nothing yet.
