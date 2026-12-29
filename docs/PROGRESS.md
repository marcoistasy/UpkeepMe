# Progress

## Current phase

Phase 0: Setup (done, awaiting user approval before Phase 1).

## Last finished step

Phase 0 complete and committed. Workspace with the seven crates
(`core`, `platform`, `safety`, `apps`, `care`, `helper`, `app`), an empty
themed Slint window at 900x600, `rustfmt.toml`, CI scripts (`scripts/ci.ps1`,
`scripts/ci.sh`, `.github/workflows/ci.yml`), GPL-3.0 root `LICENSE` plus
BCU's Apache-2.0 text and `NOTICE` in `licenses/`, `CREDITS.md`,
`docs/PARITY.md` (every section 4 item has a row, all `not started`) and
this file. Verified: `scripts/ci.ps1` passes (`cargo fmt --check`, clippy
`-D warnings`, 0 tests across 6 targets), `slint-viewer --check` exits 0,
and `upkeepme --demo` opens a window and stays running.

Setup checks passed before building: `ref/bcu/source/UninstallTools`,
`ref/mole/bin/uninstall.ps1` and `ref/mole/lib/core/file_ops.ps1` present
(Mole is the Windows branch: 62 `.ps1`, 0 `.sh`), `ref/slint-docs` has
`guide/` and `reference/`, 8 PNGs in `docs/reference-screens`, Rust 1.99.1,
`slint-viewer` 1.19.1. Image viewing works: `1-apps-light.png` shows the
reference Apps page in light mode.

Gotchas found during Phase 0:

- The workspace crate named `core` shadows std's `core` in the extern
  prelude, breaking Slint-generated code in `app`. `app` depends on the
  package as `upkeepme_core`. Do not rename it back.
- `slint-viewer --check` warns that no edition is set. Phase 1 must set
  edition 1.19 in `slint-project.json` or the build configuration.

## Open problems

- None. The window is still an empty themed placeholder; all pages arrive in
  Phase 1, which must not start until Phase 0 is committed and approved.
- Phase 0 builds the seven crates as empty stubs. Real behaviour starts in
  Phase 1 (demo-mode GUI) and Phase 2 (safety).
