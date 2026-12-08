# LESSONS — playbook for qwenboy

## Where things live
- Cargo workspace: root `Cargo.toml`, members `gb-core` (lib) + `gb-cli` (bin), resolver 2.
- `gb-core/src/lib.rs` — module list; register new modules (`bus`, `cpu`, …) here.
- `gb-core/src/bus.rs` — `Bus` trait (read/write u8) + `RamBus`: 8 KB RAM, mirror 0xA000–0xDFFF (`& 0x1FFF`), stub region 0xFD00–0xFE00 reads 0xFF, writes dropped.
- `gb-core/src/cpu.rs` — registers, flag helpers, reset (PC=0x0100, AF=0x01B0, SP=0xFFFE); `step()` not yet — next `PLAN.md` item.
- `gb-cli/src/main.rs` — `gb-cli --frames N --screenshot PATH <rom>`; hand-rolled parse (no clap), missing/invalid args → usage on stderr, exit 1; prints `not implemented`, exit 1 until emulation lands.
- `scripts/evidence.sh` — first `roms/*.gb`, 240 frames via gb-cli, writes `frame.ppm` + `evidence.txt` into `$(git rev-parse --git-dir)/openloop-evidence/`.
- `evidence.min` — colour-count ratchet, currently `1`. `verify.sh` — build → test → fmt → clippy → evidence.sh.
- `.gitignore` — `/roms/`; ROMs (Blargg `cpu_instrs`/`instr_timing`, `dmg-acid2` + reference png, `tobudx.gb`) live there, never committed.
- Docs: `GOAL.md` rules, `PLAN.md` ordered increments, `TOOLS.md` toolchain, `NOTES.md` per-increment history (append only).

## Commands that work
- `./verify.sh` — the single gate; run after every change.
- `cargo test -p gb-core`, `cargo build --all-targets`, `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`.
- `cargo run -p gb-cli -- --frames 60 --screenshot /tmp/f.ppm roms/none.gb` → `not implemented`, exit 1 (expected).
- `sh scripts/evidence.sh` → `skipped: gb-cli not implemented yet`, exit 0 (`skipped: no ROM` only if `roms/` is empty).
- rustfmt + clippy components are installed (`rustup component add rustfmt clippy` done).

## Conventions
- One small increment at a time, working unchecked `PLAN.md` items in order.
- Never mark an increment done without pasting real `scripts/evidence.sh` output into `NOTES.md`.
- `evidence.min` is a ratchet: raise it, never lower it.
- Unit tests live inline (`#[cfg(test)] mod tests`) in the same file as the code.

## Mistakes and dead ends
- Do NOT `git add -A`: 154 `target/` artifacts are tracked since the first commit; stage files explicitly (`git add gb-core/src/bus.rs`), `git rm -r --cached target` when convenient.
- Every `.rs` file must end with a trailing newline or `cargo fmt --check` fails; run `cargo fmt --all` before committing if unsure.
- clippy runs `-D warnings`: a two-arm `match` handling one arm trips `single_match` — use `if let`.
- Reset AF=0x01B0 sets Z/H/C (low nibble 0xB0); don't assert "no flags" at reset in flag tests.
- `scripts/evidence.sh` tolerates gb-cli's `not implemented` only as a stopgap (marked `shortcut:` inside it) — remove that branch when emulation lands.