# LESSONS — qwenboy playbook

## Where things live
- Cargo workspace: root `Cargo.toml`, members `gb-core` (lib) + `gb-cli` (bin); `gb-core/src/lib.rs` declares `pub mod bus; pub mod cpu;`.
- `gb-core/src/bus.rs` — `Bus` trait (`read`/`write` u8), `RamBus` (8 KB RAM 0xA000–0xDFFF mirrored via `& 0x1FFF`; elsewhere reads 0xFF, writes dropped), `RomBus::new(rom, ram)` (cart reads 0x0000–0x7FFF, cart writes dropped, rest delegates to RamBus).
- `gb-core/src/cpu.rs` — `Cpu` (pc/sp/af/bc/de/hl/halted/ime/serial; owns `bus: Option<Box<dyn Bus>>`): `Cpu::new(bus)`, `run(max_steps)` (takes/restores bus; loops `step()` until HALT or budget spent), `reset()` (PC=0x0100, AF=0x01B0, SP=0xFFFE), `step(&mut self, bus: &mut dyn Bus)`. Remaining `todo!()`: the 10 illegal bytes (0x08/0x10/0xD3/0xD9/0xDB/0xDD/0xE3/0xEB/0xED/0xFD) + 28 CB 0x00–0x1F encodings.
- `gb-cli/src/main.rs` — stub: usage `gb-cli --frames N --screenshot PATH <rom>`, hand-rolled parse (no clap), bad args → usage on stderr exit 1; always prints `not implemented`, exit 1. Next: boot a ROM via `RomBus` + `run(frames * 70_224)`.
- `scripts/evidence.sh` — runs the first `roms/*.gb` through gb-cli (240 frames), writes `frame.ppm` + `evidence.txt` under `$(git rev-parse --git-dir)/openloop-evidence/`, fails if colors < `evidence.min` (currently `1`).
- `roms/` — git-ignored (`/roms/`): cpu_instrs, instr_timing, dmg-acid2 + reference PNG, tobudx. Never commit.
- Docs: `GOAL.md` rules, `PLAN.md` ordered increments, `NOTES.md` append-only per-increment history, `ACCEPTANCE.md` milestones. `TOOLS.md` is stale (pre-bootstrap claims — ignore it).

## Commands that work
- `./verify.sh` — the gate: build → test → fmt --check → clippy -D warnings → evidence.sh. Run after every change; expect `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- `cargo test -p gb-core [name]` (single test, e.g. `exhaustive_dispatch`), `cargo build --all-targets`, `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`.

## Conventions
- Work `PLAN.md` in order, one small increment at a time — bundled increments time out (NOTES: the 23-opcode batch, the gb-cli boot attempt); paste real evidence output into `NOTES.md` before marking done.
- Ratchets, never loosened: `evidence.min` (raise only) and the `exhaustive_dispatch` trap lists (shrink as opcodes land).
- Unit tests live inline (`#[cfg(test)] mod tests`) in the same file as the code.
- Opcode tests need the `HashMap`-backed `TestBus` in `cpu.rs` tests, not `RamBus`: RamBus drops writes outside 0xA000–0xDFFF and reads 0xFF elsewhere, so code at PC 0x0100 won't be returned.

## Mistakes and dead ends
- Never `git add -A`: `target/` is tracked; stage files explicitly (`git add gb-core/src/cpu.rs`).
- Every `.rs` file must end with a newline or `cargo fmt --check` fails (even an empty file); run `cargo fmt --all` before committing.
- clippy `-D warnings`: a two-arm `match` handling one arm trips `single_match` — use `if let`; or-pattern arms avoid `match_same_arms`; SWAP must be `rotate_right(4)` (`manual_rotate` rejects the nibble-shift form). A bare literal or-pattern arm can't bind the opcode (E0425) — use `opcode` or `op @ (...)`.
- A is the HIGH byte of `af`: `af as u8` is the flag byte, `(af >> 8) as u8` is A; flag rewrites keep A with mask `af & 0xFF80` (never `0x0080` — drops A). Reset AF=0x01B0 sets Z/H/C — never assert "no flags" at reset.
- Pair index 3 is AF in `get_rr`/`set_rr` but SP in `get_rr_sp`/`inc_rr`/`dec_rr` — pick the helper that matches.
- Never double-borrow `self` across a bus read (`self.set_r(i, self.imm8(bus))` fails to compile) — read the operand into a local first; `run()` takes/restores `self.bus` for the same reason.
- RET/CALL/RST read the stack *from* SP: return addr at SP (lo) / SP+1 (hi), exactly as PUSH leaves it — tests place the stack top at SP=0xFFFC, not 0xFFFE.
- Guard arms are disjoint by bit pattern (RET `op & 0x07 == 0`, CALL `op & 0xC7 == 0xC4`, RST low bits `111`); specific opcodes (0x00, 0xCD, 0xC9) get their own arms; arm order is not load-bearing.
- Flag math mixes u8/u16: cast operands to u16 and parenthesise the LHS — `expr as u16 < x` parses as generic args.
- PC advances at fetch: 1-byte opcode → PC+1, imm8 → +2, imm16 → +3. Don't copy PC expectations between widths, and reset `cpu.pc = 0x0100` before every `step()` case in a multi-case test.
- Recompute expected AF by hand before asserting (0x80+0x80 has no H but 0x7F+0x01 does; DEC H set only when the low nibble is 0); pick observable pairs (`LD L,H` after `LD H,L` proves nothing); when an assert diff disagrees with your hand-derived list, trust the diff.
- Reviewers reject changes whose tests encode wrong expectations — a green `verify.sh` then locks in the bug (BIT mask 0x0030 and SCF/CCF wiping Z were both rejected).
- CB reg field is 0=B, 1=C, 2=D, 3=E, 4=H, 5=L, 6=(HL), 7=A — `RES 3,B` is 0x98 not 0x99, `SET 3,B` is 0xD8 not 0xD9 (trap hit twice). BIT/RES/SET need both a bit index `(sub>>3)&7` and a reg index `sub&7`.
- CB BIT: Z = bit clear, N cleared, H set, C preserved — mask `(af & 0xFF00) | (z<<7) | 0x0020 | (af & 0x0010)`. SCF/CCF/CPL keep Z: mask `af & 0xFF80`, never `af & 0xFF00`; CCF must read OLD C via `flag_c()` before rewriting.
- DMG LDH: `0xE0` (addr = 0xFF00 + imm8; writes to 0xFF01/0xFF02 are captured into `self.serial`) and `0xF0` are the read; `0xE2`/`0xF2` use BC as the port address. Serial tests encode 0xE0. `0xE0`/`0xF0` arms must precede the RET guard (`op & 7 == 0`).
- `todo!()`'s panic payload is `String`, not `&str` — downcast both in tests or every trap looks like an "unexpected panic" (`exhaustive_dispatch`).
- `scripts/evidence.sh` tolerates gb-cli's `not implemented` only as a stopgap (`shortcut:` comment) — remove that branch when emulation lands.