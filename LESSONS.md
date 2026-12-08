# LESSONS — qwenboy playbook

## Where things live
- Cargo workspace: root `Cargo.toml`, members `gb-core` (lib) + `gb-cli` (bin); register new modules in `gb-core/src/lib.rs`.
- `gb-core/src/bus.rs` — `Bus` trait (`read`/`write` u8) + `RamBus`: 8 KB RAM at 0xC000–0xDFFF mirrored at 0xA000–0xBFFF via `& 0x1FFF`; everything outside RAM reads 0xFF, writes dropped.
- `gb-core/src/cpu.rs` — `Cpu` (pc/sp/af/bc/de/hl), `reset()` (PC=0x0100, AF=0x01B0, SP=0xFFFE), `step(&mut self, bus: &mut impl Bus)` dispatch. Implemented: NOP, all LD/LDH, PUSH/POP, CALL/RET/RST + conditionals, INC/DEC rr, ADD HL, ADD/ADC, SUB/SBC, AND/OR/XOR; the rest hits `todo!()`. Helpers: `imm8`/`imm16`, `ld_r`, `get_r`/`set_r`, `get_rr`/`set_rr`, `get_rr_sp`, `push_rr`/`pop_rr`, `call`, `ret`, `cond`, `add_hl`, `alu_add`, `alu_sub`, `alu_logic`.
- `gb-cli/src/main.rs` — `gb-cli --frames N --screenshot PATH <rom>`; hand-rolled parse (no clap), bad args → usage on stderr, exit 1; prints `not implemented`, exit 1 until emulation lands.
- `scripts/evidence.sh` — runs the first `roms/*.gb` through gb-cli (240 frames), writes `frame.ppm` + `evidence.txt` under `$(git rev-parse --git-dir)/openloop-evidence/`, ratchets against `evidence.min` (currently `1`).
- `roms/` — git-ignored (`/roms/`): Blargg `cpu_instrs`/`instr_timing`, `dmg-acid2` + reference png, `tobudx.gb`. Never commit.
- Docs: `GOAL.md` rules, `PLAN.md` ordered increments, `NOTES.md` append-only per-increment history. `TOOLS.md` is stale (pre-bootstrap: claims no Cargo.toml and missing lint components — wrong; workspace exists, rustfmt+clippy installed).

## Commands that work
- `./verify.sh` — the single gate: build → test → fmt --check → clippy -D warnings → evidence.sh. Run after every change.
- `cargo test -p gb-core`, `cargo build --all-targets`, `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`.
- `cargo run -p gb-cli -- --frames 60 --screenshot /tmp/f.ppm roms/cpu_instrs.gb` → `not implemented`, exit 1 (expected until emulation lands).

## Conventions
- Work `PLAN.md` in order, one small increment at a time; never mark an increment done without pasting real evidence output into `NOTES.md`.
- `evidence.min` is a ratchet: raise it, never lower it.
- Unit tests live inline (`#[cfg(test)] mod tests`) in the same file as the code.
- Opcode tests need the `HashMap`-backed `TestBus` in `cpu.rs` tests, not `RamBus`: RamBus drops writes outside 0xA000–0xDFFF and reads 0xFF elsewhere, so PC 0x0100 won't return stored bytes.

## Mistakes and dead ends
- Never `git add -A`: `target/` is tracked in this repo (192 build artifacts); stage files explicitly (`git add gb-core/src/cpu.rs`), `git rm -r --cached target` when convenient.
- Every `.rs` file must end with a newline or `cargo fmt --check` fails (even an empty file); run `cargo fmt --all` before committing.
- clippy runs `-D warnings`: a two-arm `match` handling one arm trips `single_match` — use `if let`; or-pattern arms (`0xC5 | 0xD5 | ...`) avoid `match_same_arms`.
- A is the HIGH byte of `af`: `af as u8` is the flag byte, `(af >> 8) as u8` is A. When rewriting flags, keep A with mask `af & 0xFF80` (not `0x0080` — drops A). Reset AF=0x01B0 sets Z/H/C — never assert "no flags" at reset.
- Pair index 3 is AF in `get_rr`/`set_rr` but SP in `get_rr_sp`/`inc_rr`/`dec_rr` (INC/DEC rr, ADD HL,rr) — pick the helper that matches.
- Never double-borrow `self` across a bus read: `self.set_r(i, self.imm8(bus))` and `self.call(self.imm16(bus), bus)` fail to compile — read the operand into a local first (see `ld_r`, `call` in `cpu.rs`).
- RET/CALL/RST read/write the stack *from* SP: the return address sits at SP (lo) / SP+1 (hi), exactly as PUSH leaves it — in tests place the stack top at SP=0xFFFC, not 0xFFFE.
- Guard arms are disjoint by bit pattern (RET `op & 0x07 == 0`, CALL `op & 0xC7 == 0xC4`, RST low bits `111`): no ordering trap between them; specific opcodes (0x00, 0xCD, 0xC9) get their own arms before the guards.
- Flag math mixes u8/u16: cast operands to u16; `expr as u16 < x` parses as generic args — parenthesise the LHS `((a & 0x0F) as u16) < ...`.
- Pick observable test pairs: `LD L,H` after `LD H,L` proves nothing (H already overwritten) — use e.g. `LD L,D`.
- `scripts/evidence.sh` tolerates gb-cli's `not implemented` only as a stopgap (marked `shortcut:` inside it) — remove that branch when emulation lands.