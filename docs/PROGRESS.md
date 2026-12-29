# Progress

## Current phase

Phase 1: The whole GUI in demo mode — steps 1, 2, 3 and 4a done
(theme, base controls, gallery page, window frame, sidebar, tray,
and the Apps page). Step 4b (Review and Run sheets) next. Phase 0
done and approved.

## Last finished step

Phase 1, step 4a: built the Apps page, `crates/app/ui/apps.slint`,
from section 8, Apps, and the reference pictures
`docs/reference-screens/1-apps-light.png` and `1-apps-dark.png`:
header, search, Filter menu, Refresh, the `6 selected, 28.4 GB`
sub-line, sort headers (Name, Size, Installed), a virtualised
ListView over 1,000 demo apps and a 340 px details panel. Reused
Label, Button, CheckBox, SearchField, Menu, SidePanel and
ProgressLine. One new control, `AppRow` (tick or lock, icon
square, name + publisher, tag, Size and Installed columns), added
to the gallery. Slint 1.19 has no `for`/`while` statements, so the
Rust controller `crates/app/src/demo_apps.rs` owns the model,
filtering, sorting and selection and pushes the visible rows to the
page; `crates/upkeepme-core/src/demo.rs` generates the
deterministic 1,000 apps (the first 13 verbatim from the reference
picture) and `scripts/gen-apps-json.py` mirrors it for
`slint-viewer --load-data`. All seven section 8 states are built:
scanning, results, empty, no matches, partly failed, fully failed
and needs-administrator-rights. Keyboard: Ctrl+F focuses search,
Ctrl+A selects the filtered list, Space toggles the focused row,
F5 rescans, Esc closes the top layer, Shift-click selects a range,
Ctrl+Enter requests Review through the Shell. Demo data only:
nothing here reads the registry, touches files or starts processes.
Screenshots in `docs/screens/`: Apps at 1180x760 and 900x600 in
light and dark, plus menu, details and all seven states.
Verified: `slint-viewer --check` exits 0 for all six `.slint`
files, `scripts/ci.ps1` passes (fmt, clippy `-D warnings`, 6
tests), and the app starts under `--demo` and stays up.

Differences from the plan, recorded rather than built ahead:
search is a case-insensitive prefix match on name or publisher
because Slint 1.19 has no `contains` on strings; the Publisher
sort header shows only above 700 px; the Refresh button is text
until icons arrive; the details panel's Lock, Open install folder
and Copy name buttons only `debug()` for now; Invert is wired in
Rust but has no UI trigger yet; and a demo rescan flips the scan
state immediately back to results because there is no async scan.
The Review and Run sheets behind the tray are step 4b; the other
pages arrive in step 5.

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
the Review sheet behind it arrive with step 4b, and Settings wiring
arrives with step 5; the frame's `tray-summary`, `tray-cleared` and
`review-requested` callbacks are forwarded to `MainWindow`, whose
review and clear handlers are stubs until the sheets land. NavRow
icons are single letters until real icons arrive; the compact-mode
tooltip for a hovered icon is not built yet.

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

- Step 4b (Review and Run sheets) is next; do not build the other
  pages ahead of it. The tray's Review request currently only sets
  `tray-mode` on the demo window.
- Step 4a differences from the plan are listed under "Last finished
  step" above (prefix-only search, details-panel buttons that only
  `debug()`, Invert wired but no UI trigger).
- Chivo font files are not yet in `ui/fonts/` (see Steps 1 and 2
  summary).
- Phase 0's crates other than the demo-data module are still empty
  stubs. Real behaviour starts in Phase 2 (safety) and Phase 3
  (finding apps).
