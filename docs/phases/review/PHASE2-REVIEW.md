# Phase 2 review: Safety

**Status:** Done. The user approved it.

This is the summary. The full evidence is in `docs/history/PHASE2-REVIEW-EVIDENCE.md`. The prompts are short versions. Use them again after any change to `crates/safety`.

### Part 1: Every rule has two tests

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and section 7 of `docs/PLAN.md`. Review `crates/safety`, part 1 only.
>
> 1. For each of the thirteen rules, name one test that must refuse and a similar one that must allow.
> 2. If one is missing, write it. Never weaken a rule.

### Part 2: Break the rules

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and section 7 of `docs/PLAN.md`. Review `crates/safety`, part 2 only.
>
> Break rules 1 to 13 one at a time. Write down which test failed, then put the file back with `git checkout -- <file>`. If none failed, write a better test.

### Part 3: Attacks

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and section 7 of `docs/PLAN.md`. Review `crates/safety`, part 3 only.
>
> Try these in a temporary folder: a junction in a parent folder, a folder swapped after the check, a file added after the walk, a short name, trailing dots, a name in another alphabet, and an exclusion file that cannot be read. Nothing may be lost.

## Results

- Every rule has a test that refuses and a similar one that allows. Every broken rule was caught.
- Fixed during the review: reserved device names are refused, and the owner is checked again before every entry.
- Fixed after a second look: 32-bit uninstall keys, Store package folders, short names in uninstall commands, and `steamapps` folders.
- Not tested: an exclusion file locked by another program, and a file added in the instant between the last check and Windows' recycle call.
- **Still open for step 5q:** an administrator can be a different user. The program-folder permission must not be used in the helper until that step is done.
