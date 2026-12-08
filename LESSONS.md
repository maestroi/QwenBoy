# LESSONS — qwenboy playbook

## Where things live
- Cargo workspace: root `Cargo.toml`, members `gb-core` (lib) + `gb-cli` (bin); `gb-core/src/lib.rs` declares `pub mod bus; pub mod cpu;`.
- `gb-core/src/bus.rs` — `Bus` trait (`read`/`write` u8) + `RamBus`: 8 KB RAM 0xA000–0xDFFF mirrored via `& 0x1FFF`; outside RAM reads 0xFF, writes dropped.
- `gb-core/src/cpu.rs` — `Cpu` (pc/sp/af/bc/de/hl/halted/ime/serial; owns `bus: Option<Box<dyn Bus>>`): `Cpu::new(bus)`, `run()` (loops `step()` until halted, bus take/restore), `reset()` (PC=0x0100, AF=0x01B0, SP=0xFFFE), `step(&mut self, bus: &mut dyn Bus)`. `run()` has no step budget — gb-cli's frames increment needs one.
- Still `todo!()` in `cpu.rs`: LD (BC)/(DE)/(C), LD (HL),n, LD (a16),A, LDI/LDD, rotates 0x07/0x0F/0x17/0x1F, all immediate ALU 0xC6/CE/D6/DE/E6/EE/F6/FE — needed before cpu_instrs passes. The 0xE2 LDH arm captures writes to 0xFF01/0xFF02 into `self.serial` (no test yet).
- `gb-cli/src/main.rs` — stub: usage `gb-cli --frames N --screenshot PATH <rom>`, hand-rolled parse (no clap), bad args → usage on stderr exit 1; always prints `not implemented`, exit 1.
- `scripts/evidence.sh` — runs the first `roms/*.gb` through gb-cli (240 frames), writes `frame.ppm` + `evidence.txt` under `$(git rev-parse --git-dir)/openloop-evidence/`, fails if colors < `evidence.min` (currently `1`).
- `roms/` — git-ignored (`/roms/`): cpu_instrs, instr_timing, dmg-acid2 + reference PNG, tobudx. Never commit.
- Docs: `GOAL.md` rules, `PLAN.md` ordered increments, `NOTES.md` append-only per-increment history, `ACCEPTANCE.md` milestones. `TOOLS.md` is stale (pre-bootstrap claims — ignore it).

## Commands that work
- `./verify.sh` — the gate: build → test → fmt --check → clippy -D warnings → evidence.sh. Run after every change; expect `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- `cargo test -p gb-core [name]` (single test, e.g. `exhaustive_dispatch`), `cargo build --all-targets`, `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`.

## Conventions
- Work `PLAN.md` in order, one small increment at a time (bundled increments time out — see NOTES inc 29 attempt); paste real evidence output into `NOTES.md` before marking done.
- `evidence.min` is a ratchet: raise it, never lower it.
- Unit tests live inline (`#[cfg(test)] mod tests`) in the same file as the code.
- Opcode tests need the `HashMap`-backed `TestBus` in `cpu.rs` tests, not `RamBus`: RamBus drops writes outside 0xA000–0xDFFF and reads 0xFF elsewhere, so code at PC 0x0100 won't be returned.

## Mistakes and dead ends
- Never `git add -A`: `target/` is tracked; stage files explicitly (`git add gb-core/src/cpu.rs`), `git rm -r --cached target` when convenient.
- Every `.rs` file must end with a newline or `cargo fmt --check` fails (even an empty file); run `cargo fmt --all` before committing.
- clippy `-D warnings`: a two-arm `match` handling one arm trips `single_match` — use `if let`; or-pattern arms avoid `match_same_arms`, but a bare literal arm can't bind the opcode (E0425) — use `opcode` or bind with `op @ (...)`; SWAP must be `rotate_right(4)` (`manual_rotate` rejects the nibble-shift form).
- A is the HIGH byte of `af`: `af as u8` is the flag byte, `(af >> 8) as u8` is A; flag rewrites keep A with mask `af & 0xFF80` (not `0x0080` — drops A). Reset AF=0x01B0 sets Z/H/C — never assert "no flags" at reset.
- Pair index 3 is AF in `get_rr`/`set_rr` but SP in `get_rr_sp`/`inc_rr`/`dec_rr` — pick the helper that matches.
- Never double-borrow `self` across a bus read (`self.set_r(i, self.imm8(bus))`, `self.call(self.imm16(bus), bus)` fail to compile) — read the operand into a local first; `run()` takes/restores `self.bus` for the same reason.
- RET/CALL/RST read the stack *from* SP: return addr at SP (lo) / SP+1 (hi), exactly as PUSH leaves it — tests place the stack top at SP=0xFFFC, not 0xFFFE.
- Guard arms are disjoint by bit pattern (RET `op & 0x07 == 0`, CALL `op & 0xC7 == 0xC4`, RST low bits `111`); specific opcodes (0x00, 0xCD, 0xC9) get their own arms; arm order is not load-bearing.
- Flag math mixes u8/u16: cast operands to u16; parenthesise the LHS — `expr as u16 < x` parses as generic args.
- Recompute expected AF by hand before asserting (0x80+0x80 has no H but 0x7F+0x01 does; DEC H set only when the low nibble is 0; SLA with operand 0x40 gives C=0); pick observable pairs (`LD L,H` after `LD H,L` proves nothing); when an assert diff disagrees with your hand-derived list, trust the diff.
- CB reg field is 0=B, 1=C, 2=D, 3=E, 4=H, 5=L, 6=(HL), 7=A — `RES 3,B` is 0x98 not 0x99, `SET 3,B` is 0xD8 not 0xD9 (trap hit twice). BIT/RES/SET need both a bit index `(sub>>3)&7` and a reg index `sub&7`.
- CB BIT: Z = bit clear, N cleared, H set, C preserved — mask `(af & 0xFF00) | (z<<7) | 0x0020 | (af & 0x0010)`; a rejected attempt used H+C (0x0030), forcing C=1. SCF/CCF/CPL keep Z: mask `af & 0xFF80`, never `af & 0xFF00` (a rejected attempt wiped Z); CCF must read OLD C via `flag_c()` before rewriting — a bare `^ 0x0010` always sets C instead of toggling.
- PC advances at fetch in `step()`: 1-byte opcode → PC+1, imm8 → +2, imm16 → +3 — don't copy PC expectations between widths (the DAA test copied CB's 0x0102).
- `todo!()`'s panic payload is `String`, not `&str` — downcast both in tests or every trap looks like an "unexpected panic" (`exhaustive_dispatch`).
- Reviewers reject changes whose test rows encode wrong expectations — a green `verify.sh` then locks in the bug; recompute flag masks from DMG semantics before writing tests.
- `scripts/evidence.sh` tolerates gb-cli's `not implemented` only as a stopgap (`shortcut:` comment) — remove that branch when emulation lands.