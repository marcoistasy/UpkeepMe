# Progress

## Current phase

Phase 1: The whole GUI in demo mode — steps 1, 2 and 3 done (theme,
base controls, gallery page, window frame, sidebar and tray). Step 4
(Apps, Review and Run) next. Phase 0 done and approved.

## Last finished step

Phase 1, step 3: built `crates/app/ui/frame.slint` (NavRow, Sidebar,
Tray and the Shell Window) from the section 8, Window description
and the Apps reference pictures; `crates/app/ui/main.slint` now hosts
the Shell with a placeholder content page. Reused the existing
controls only: Label and Button for the tray, everything else is
composition of Theme values. One new control, NavRow, because Row's
fixed icon-square and right zones do not fit a navigation entry. One
new Button variant, `link` (text only, Petrol, borderless) for the
tray's Clear. Theme gained four values the frame needs:
`sidebar-width-compact` 64 px, `control-height` 36 px, `nav-icon-size`
20 px, `nav-figure-width` 72 px. The sidebar is 200 px and shrinks
to icons below 1000 px (checked at 900x600); the tray rises to 56 px
on the first item (180 ms) with a yellow count tag. Keyboard: Tab to
a nav row, Space or Enter selects, Ctrl+Enter requests Review. The
Rust side accepts `--demo`, reads the Windows theme through a new
read-only `platform::windows_dark_mode()` probe (`Option<bool>`,
never called in demo mode) and sets the native title bar dark with
the theme via `platform::set_title_bar_dark`. Added dependencies the
plan names: `windows` 0.62 (platform and app) and
`raw-window-handle` 0.6 (app, for the HWND). Screenshots in
`docs/screens/`: frame at 1180x760 and 900x600 in light and dark,
all viewed and fixed (sidebar width bounds, tray dot/count overlap,
nav icon glyphs replaced with letters until real icons arrive).
Verified: `slint-viewer --check` exits 0 for all five `.slint`
files, `scripts/ci.ps1` passes (fmt, clippy `-D warnings`, 0
tests), and the app starts under `--demo` and stays up.

Steps 1 and 2 summary: step 1 built `crates/app/ui/theme.slint`
(every section 8 colour, type role, spacing step, corner, row height,
sidebar/tray/panel widths, Chivo family name; light/dark resolved
from a `dark` property) and `crates/app/ui/controls.slint` (Button,
CheckBox with partial state, Switch, SearchField, Label, Row, Menu,
Tooltip, Tabs, Sheet, SidePanel, ProgressLine, LineChart; 2 px
Petrol focus rings; theme values only — no raw colours in either
file). Step 2 built `crates/app/ui/gallery.slint` showing every
control in every state, driven by public properties for
`slint-viewer --load-data`. Screenshots in `docs/screens/`: gallery
at 1180x760 and 900x600 in light and dark, plus menu, sheet and
side-panel variants.

Open for steps 1 and 2, recorded here rather than built ahead: Chivo
font files are not yet in `ui/fonts/` (the theme names the family; the
platform default stands in until the SIL OFL files land in
`slint-project.json` `fonts`).

Step 3 is done, but the tray item list (clicking the summary) and
the Review sheet behind it arrive with step 4, and Settings wiring
arrives with step 5; the frame's `tray-summary`, `tray-cleared` and
`review-requested` callbacks have no handlers yet. The tray's Clear
and Review buttons therefore only fire callbacks. NavRow icons are
single letters until real icons arrive with the Apps page; the
compact-mode tooltip for a hovered icon is not built yet. The
content placeholder in `main.slint` is replaced by the Apps page in
step 4.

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

- None outstanding. Next: Phase 1, step 4 (Apps, Review and Run);
  do not build the other pages ahead of it.
- Phase 0's seven crates are still empty stubs. Real behaviour starts in
  Phase 2 (safety) and Phase 3 (finding apps); demo data arrives with
  the Phase 1 pages.
