# Phase 3 review: Finding apps

**Status:** Done. The user approved it on 2027-01-01.

This is the summary. The full evidence is in `docs/history/PHASE3-REVIEW-EVIDENCE.md`. The prompts are short versions. Use them again after any change to how apps are found.

### Part 1: Rules and tests

**Status:** Done

**Prompt:**

> Read `AGENTS.md`. Review one step of `docs/phases/steps/PHASE3-STEPS.md`. I will name it: (3a to 3h).
>
> 1. For each rule in its details, name the function and a test that fails if the rule is broken.
> 2. If there is no such test, write one.

### Part 2: Break the rules

**Status:** Done

**Prompt:**

> Read `AGENTS.md`. Break these rules in `crates/apps` and `crates/upkeepme-core`, one at a time. Write down which test failed, then put the file back with `git checkout -- <file>`.
>
> - Two apps with different install folders never merge.
> - An incomplete registry list stops the search for unregistered apps.
> - A saved row cannot be ticked.
> - Results of an older scan are dropped.
> - An unknown size is not counted as 0.

### Part 3: Compare with BCU

**Status:** Done

**Prompt:**

> Read `AGENTS.md`. I saved an export from BCU and one from UpkeepMe outside the repo: (paths).
>
> 1. Match them by registry key or package name, then by name.
> 2. Explain every app that is in only one of them. "Different by design" needs the rule that causes it.
> 3. Put only reasons and counts in `docs/PARITY.md`, never app names.

## Results

- 64 rules were broken on purpose. Every one was caught, after 4 better tests.
- BCU comparison on two PCs: the registry apps and Windows Features were identical. Differences are listed in `docs/PARITY.md`.
- Fixed: merging 5,000 entries took over a minute and now takes under a second, short folder names made installed apps look unregistered, and two tests depended on timing.
- On the user's PC: first rows in 0.11 s, or 0.02 s with the saved list. A whole scan takes 1.6 s.
- Not tested on a real PC: a drive that is disconnected during a scan, and an app that is uninstalled during one.
