#!/bin/sh
# Verify: build + test (+ cheap lint) for the Rust workspace described in GOAL.md.
set -e
cd "$(dirname "$0")"

if [ ! -f Cargo.toml ]; then
  echo "verify: no Cargo.toml yet - nothing to build or test (bootstrap state)"
  exit 0
fi

command -v cargo >/dev/null 2>&1 || { echo "verify: cargo not found" >&2; exit 1; }

cargo build --all-targets
cargo test

# Cheap lint: skip components that aren't installed on this machine.
if cargo fmt --version >/dev/null 2>&1; then
  cargo fmt --all -- --check
fi
if cargo clippy --version >/dev/null 2>&1; then
  cargo clippy --all-targets -- -D warnings
fi

# GOAL.md evidence rule: run the evidence script once it exists.
if [ -f scripts/evidence.sh ]; then
  sh scripts/evidence.sh
fi

echo "verify: OK"
