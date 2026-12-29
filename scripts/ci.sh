#!/bin/sh
# CI script for UpkeepMe: format check, lint with warnings as errors, then tests.
set -e
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
