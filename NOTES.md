# NOTES

## Phase 0, increment 1 — lint components
- `rustup component add rustfmt clippy` succeeded; verified: `rustfmt 1.11.0-stable`, `clippy 0.1.100`.
- `./verify.sh` output: `verify: no Cargo.toml yet - nothing to build or test (bootstrap state)` (exit 0).
- No LESSONS.md/HINTS.md present; TOOLS.md confirms lint steps were intentionally absent pre-bootstrap.

## Phase 0, increment 2 — cargo workspace
- `cargo build -p gb-core`: `Compiling gb-core v0.1.0 (/home/openloop/openloop-projects/qwenboy/gb-core)` / `Finished dev profile [unoptimized + debuginfo] target(s) in 0.04s`.
- `./verify.sh` after fix: `verify: OK`. Dead end: a zero-byte `lib.rs` fails `cargo fmt --check` (rustfmt wants a trailing newline) — fixed with `printf '\n'`.
