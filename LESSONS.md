# LESSONS — qwenboy playbook

## Where things live
- Cargo workspace: root `Cargo.toml`, members `gb-core` (lib) + `gb-cli` (bin); register new modules in `gb-core/src/lib.rs`.
- `gb-core/src/bus.rs` — `Bus` trait + `RamBus`: 8 KB RAM, mirror 0xA000–0xDFFF via `& 0x1FFF`; stub 0xFD00–0xFE00 reads 0xFF, writes dropped.
- `gb-core/src/cpu.rs` — registers, flag helpers, reset (PC=0x0100, AF=0x01B0, SP=0xFFFE); `step(&mut self, bus: &mut impl Bus)` dispatches NOP, LD loads, PUSH/POP, RET; helpers `ld_r`, `get_rr`/`set_rr`, `push_rr`/`pop_rr`, `ret`, `cond`; every other opcode is `todo!()`.
- `gb-cli/src/main.rs` — `gb-cli --frames N --screenshot PATH <rom>`; hand-rolled parse (no clap), bad args → usage on stderr, exit 1; prints `not implemented`, exit 1 until emulation lands.
- `scripts/evidence.sh` — runs the first `roms/*.gb` through gb-cli (240 frames), writes `frame.ppm` + `evidence.txt` under `$(git rev-parse --git-dir)/openloop-evidence/`, ratchets against `evidence.min` (currently `1`).
- `.gitignore` — only `/roms/`; ROMs (Blargg `cpu_instrs`/`instr_timing`, `dmg-acid2` + reference png, `tobudx.gb`) live there, never committed.
- Docs: `GOAL.md` rules, `PLAN.md` ordered increments, `TOOLS.md` toolchain, `NOTES.md` per-increment history (append only).

## Commands that work
- `./verify.sh` — the single gate: build → test → fmt --check → clippy -D warnings → evidence.sh. Run after every change.
- `cargo test -p gb-core`, `cargo build --all-targets`, `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`.
- `cargo run -p gb-cli -- --frames 60 --screenshot /tmp/f.ppm roms/none.gb` → `not implemented`, exit 1 (expected until emulation lands).

## Conventions
- Work `PLAN.md` in order, one small increment at a time; never mark an increment done without pasting real evidence output into `NOTES.md`.
- `evidence.min` is a ratchet: raise it, never lower it.
- Unit tests live inline (`#[cfg(test)] mod tests`) in the same file as the code.
- Opcode tests need the `HashMap`-backed `TestBus` in `cpu.rs` tests, not `RamBus`: RamBus drops writes outside 0xA000–0xDFFF and reads 0xFF elsewhere, so PC 0x0100 won't return stored bytes.

## Mistakes and dead ends
- Never `git add -A`: `target/` is tracked in this repo (192 artifacts); stage files explicitly (`git add gb-core/src/cpu.rs`), `git rm -r --cached target` when convenient.
- Every `.rs` file must end with a newline or `cargo fmt --check` fails (even an empty file); run `cargo fmt --all` before committing.
- clippy runs `-D warnings`: a two-arm `match` handling one arm trips `single_match` — use `if let`; or-pattern arms (`0xC5 | 0xD5 | ...`) avoid `match_same_arms`.
- A is the HIGH byte of `af`: reading A as `af as u8` returns the flag byte. Reset AF=0x01B0 sets Z/H/C (low nibble 0xB0) — never assert "no flags" at reset.
- `self.set_r(i, self.imm8(bus))` double-borrows `self` — read the operand into a local first (see the `ld_r` helper in `cpu.rs`).
- RET pops *from* SP: return address sits at SP (lo) / SP+1 (hi), exactly as PUSH leaves it — in tests place the stack top at SP=0xFFFC, not 0xFFFE.
- `scripts/evidence.sh` tolerates gb-cli's `not implemented` only as a stopgap (marked `shortcut:` inside it) — remove that branch when emulation lands.