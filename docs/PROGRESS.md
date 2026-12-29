# Progress

## Current phase

Phase 1: The whole GUI in demo mode — steps 1 and 2 done (theme, base
controls, gallery page). Step 3 (window frame, sidebar and tray) next.
Phase 0 done and approved.

## Last finished step

Phase 1, steps 1 and 2: step 1 built `crates/app/ui/theme.slint` (every
section 8 colour, type role, spacing step, corner, row height,
sidebar/tray/panel widths, Chivo family name; light/dark resolved from
a `dark` property) and `crates/app/ui/controls.slint` (Button, CheckBox
with partial state, Switch, SearchField, Label, Row, Menu, Tooltip,
Tabs, Sheet, SidePanel, ProgressLine, LineChart; 2 px Petrol focus rings;
theme values only — no raw colours in either file). Step 2 built
`crates/app/ui/gallery.slint` showing every control in every state,
driven by public properties for `slint-viewer --load-data`. Screenshots
in `docs/screens/`: gallery at 1180x760 and 900x600 in light and dark,
plus menu, sheet and side-panel variants. Verified: `slint-viewer
--check` exits 0 for all three files, `scripts/ci.ps1` passes (fmt,
clippy `-D warnings`, 0 tests), and the screenshots were viewed and fixed
(layout `horizontal-stretch`/`vertical-stretch` defaults,
`TouchArea.has-hover`, `PointerEventKind` probe, base-less component
roots clipping `@children`).

Open for steps 1 and 2, recorded here rather than built ahead: Chivo font files
are not yet in `ui/fonts/` (the theme names the family; the platform
default stands in until the SIL OFL files land in
`slint-project.json` `fonts`), and the window still uses the Phase 0
placeholder. The theme is switched by the gallery's `dark` property;
wiring it to the Windows theme and Settings is step 3.

Setup fixes after Phase 0:

- The crate formerly named `core` was renamed to `upkeepme-core`
  (`crates/upkeepme-core`); every crate now depends on it as
  `upkeepme_core`. No workspace package or dependency alias is called
  `core`, `std` or `alloc`.
- Slint edition 1.19 is set in `crates/app/slint-project.json`
  (`"edition": "1.19"`, `main`: `ui/main.slint`). `crates/app/build.rs`
  compiles the project folder (`slint_build::compile(".")`), and
  `slint-viewer` checks/screenshots of a single `.slint` file pass
  `--project-root crates/app`. `main.rs` uses only
  `slint::include_modules!()`, no `slint!` macro, so no edition
  attribute is needed yet.

## Open problems

- None outstanding. Next: Phase 1, step 3 (window frame, sidebar and
  tray); do not build pages ahead of the frame.
- Phase 0's seven crates are still empty stubs. Real behaviour starts in
  Phase 2 (safety) and Phase 3 (finding apps); demo data arrives with
  the Phase 1 pages.
