param()

$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
