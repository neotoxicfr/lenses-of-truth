#!/bin/sh
# ci.sh: every check, run by hand before a commit (GitHub Actions runs fmt, clippy, the tests and cargo-deny too).
# rustfmt, clippy with warnings denied, tests (nextest, then doc tests), unused dependencies (machete),
# known vulnerabilities, licences, duplicates and sources of the dependencies (cargo-deny).
set -eu
cd "$(dirname "$0")/.."
cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo nextest run --release
cargo test --release --doc
cargo machete
cargo deny check
echo "ci: all good"
