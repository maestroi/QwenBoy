# LESSONS — playbook for qwenboy

## Where things live
- Cargo workspace: root `Cargo.toml`, members `gb-core` (lib) and `gb-cli` (bin), resolver 2.
- `gb-core/src/lib.rs` — emulator library (placeholder; keep it non-empty, see mistakes).
- `gb-cli/src/main.rs` — CLI `gb-cli --frames N --screenshot PATH <rom>`; hand-rolled arg parse, no clap dep; missing/invalid args print usage to stderr, exit 1; emulation not implemented yet, so it prints `not implemented`, exit 1.
- `scripts/evidence.sh` — finds first `roms/*.gb`, runs gb-cli for 240 frames, writes `frame.ppm` + `evidence.txt` into `$(git rev-parse --git-dir)/openloop-evidence/`; prints `skipped: no ROM`, exit 0 when `roms/` is empty.
- `evidence.min` — colour-count ratchet; absent so far (script defaults min to 0 until it is created with `1`).
- `verify.sh` — build → test → fmt → clippy → evidence.sh; before `Cargo.toml` existed it printed a note and exited 0.
- `.gitignore` — `/roms/`; test ROMs (Blargg `cpu_instrs`, `instr_timing`, `dmg-acid2`) and Tobu Tobu Girl go under `roms/`, never committed.
- Docs: `GOAL.md` (rules), `PLAN.md` (ordered increments), `TOOLS.md` (toolchain), `NOTES.md` (per-increment history).

## Commands that work
- `./verify.sh` — the single gate; run after every change.
- `cargo build --all-targets`, `cargo test`, `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`.
- `cargo run -p gb-cli -- --frames 60 --screenshot /tmp/f.ppm roms/none.gb` → `not implemented`, exit 1 (expected until emulation lands).
- `sh scripts/evidence.sh` → `skipped: no ROM`, exit 0 while no ROM exists.
- rustfmt + clippy are installed (`rustup component add rustfmt clippy` already done).

## Conventions
- One small increment at a time (one function or one file), following unchecked items in `PLAN.md` in order.
- Never mark an increment done without pasting real `scripts/evidence.sh` output into `NOTES.md`.
- `evidence.min` is a ratchet: raise it, never lower it.

## Mistakes and dead ends
- Do NOT `git add -A`: 131 `target/` build artifacts are tracked since the first workspace commit. Stage files explicitly (`git add gb-core/src/main.rs Cargo.toml` style); untrack `/target/` when convenient.
- Every `.rs` file must end with a trailing newline or `cargo fmt --check` fails (bit empty `lib.rs` and a no-newline `main.rs`); run `cargo fmt --all` before committing if unsure.
- `scripts/evidence.sh` run path is untestable until a ROM sits in `roms/` — it only exercises the skipped branch now.
- Do not mistake a pre-bootstrap `verify: OK`-style note for a real pass; it means nothing was built.