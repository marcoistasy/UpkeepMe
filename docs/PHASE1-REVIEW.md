# Phase 1 review: The whole GUI in demo mode

**Status:** Done. The user approved the screenshots.

The prompts are short versions, kept as a record. Part 2 is useful again after any larger change to the GUI.

### Part 1: Mouse and keyboard

**Status:** Done

**Prompt:**

> Read `AGENTS.md`. Review Phase 1, part 1 only.
>
> 1. Go from ticking an app to the Finished screen with the mouse only, then with the keyboard only. Use real events in `keyboard_tests.rs`.
> 2. Check that each page that scans has all seven states from section 8 of `docs/PLAN.md`.

### Part 2: How it looks

**Status:** Done

**Prompt:**

> Read `AGENTS.md`. Review Phase 1, part 2 only.
>
> 1. Take demo screenshots of every page in light and dark, at 900 by 600 and 1180 by 760. Save them in `docs/screens`, which is not in Git.
> 2. Look for clipped text, uneven spacing, missing focus rings, faint text and colours that are not in the theme.
> 3. Fix what is wrong. Then ask me to look.

## Results

- The full path worked with the mouse alone and the keyboard alone.
- Searching 1,000 apps took under 50 ms.
- Faults fixed: ticking an app did nothing, arrow keys did not work inside a row, and the tray's line was in the wrong place.
