# Progress

## Current phase

Phase 0: Setup (done, awaiting user approval before Phase 1).

## Last finished step

Phase 0 complete and committed. Workspace with the seven crates
(`upkeepme-core`, `platform`, `safety`, `apps`, `care`, `helper`, `app`), an empty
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

- None. The window is still an empty themed placeholder; all pages arrive in
  Phase 1, which must not start until Phase 0 is committed and approved.
- Phase 0 builds the seven crates as empty stubs. Real behaviour starts in
  Phase 1 (demo-mode GUI) and Phase 2 (safety).
