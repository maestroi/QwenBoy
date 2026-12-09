# LESSONS — qwenboy playbook

## Where things live
- Workspace `Cargo.toml`: `gb-core` (lib) + `gb-cli` (bin); `gb-core/src/lib.rs` declares `bus`, `cartridge`, `cpu`, `interrupts`, `ppu`, `timer`.
- `gb-core/src/cpu.rs` (~2560 lines — `grep -n`, don't read whole): `Cpu` owns `bus: Option<Box<dyn Bus>>`; `step(&mut self, bus: &mut dyn Bus) -> u32` returns cycles; `run(max_steps)` polls interrupts, steps, ticks. Reset PC=0x0100, AF=0x01B0, SP=0xFFFE; EI sets `ime_pending`, consumed at next step's top. Only `todo!()` left: the 10 illegal bytes 0x08/0x10/0xD3/0xD9/0xDB/0xDD/0xE3/0xEB/0xED/0xFD.
- `gb-core/src/bus.rs` — `Bus` trait (`read`/`write`/`tick`); `RamBus` (RAM mirrored `& 0x1FFF`, VRAM, HRAM; OAM/IO stubs read 0xFF, writes dropped); `RomBus` (Mbc1 cart reads 0x0000–0x7FFF, writes 0x0000–0x5FFF → Mbc1, Timer 0xFF04–07, IF 0xFF0F, IE 0xFFFF, rest → RamBus). `timer.rs` Timer; `cartridge.rs` `Header::parse` + `Mbc1`; `interrupts.rs` IF/IE (dispatch in `Cpu::poll_interrupts`); `ppu.rs` registers + BG/window/sprite render, NOT bus-wired.
- `gb-cli/src/main.rs` — `--frames N <rom>` runs `RomBus` + `run(frames * 70_224)`, prints serial; `--screenshot <path>` writes P6 PPM after the run (solid BGP colour only).
- `scripts/evidence.sh` + `evidence.min` (ratchet, `1`); `roms/` git-ignored: cpu_instrs, instr_timing, dmg-acid2 (+ reference PNG), tobudx — never commit.
- Docs: `GOAL.md`, `PLAN.md` (ordered increments), `NOTES.md` (append-only history), `ACCEPTANCE.md`; `TOOLS.md` is stale (bootstrap-era) — ignore it.

## Commands that work
- `./verify.sh` — gate: build → test → `fmt --check` → `clippy -D warnings` → evidence.sh. Its `skipped: gb-cli not implemented yet` is an ACCIDENT: gb-cli's panic payload contains "not implemented" and matches evidence.sh's stub arm — real regressions pass silently.
- `cargo test -p gb-core [name]`, `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo build --all-targets`.
- ROM runs need `--release`: `cargo run -q --release -p gb-cli -- --frames 1000 roms/cpu_instrs.gb` — debug times out; release does ~40M steps/s.

## Conventions
- Work `PLAN.md` one small increment at a time — bundled increments time out (the 23-opcode batch, the gb-cli boot, milestone runs).
- Paste real evidence output into `NOTES.md` before marking done; ratchets never loosened (`evidence.min`, `exhaustive_dispatch` trap lists).
- Tests live inline (`#[cfg(test)] mod tests`); opcode tests use the `HashMap` `TestBus` in `cpu.rs`, not `RamBus` (RamBus reads 0xFF and drops writes outside RAM/VRAM/HRAM, so opcode bytes at PC 0x0100 never come back).
- Commit `Cargo.lock` with manifest changes; `git add` explicit paths.

## Mistakes and dead ends
- Never `git add -A`: `target/` is tracked — a stale committed rlib can link "Fresh" and break builds (E0433); fix with `touch gb-core/src/*.rs` (`cargo clean -p gb-core` does NOT remove it). Every `.rs` must end with a newline or `cargo fmt --check` fails — run `cargo fmt --all` before verifying.
- clippy `-D warnings`: two-arm `match` → `if let` (`single_match`); or-patterns avoid `match_same_arms`; SWAP must be `rotate_right(4)`; a bare literal or-pattern arm can't bind (E0425) — use `opcode` or `op @ (...)`; `#[derive(Default)]` avoids `new_without_default`; struct-update `Ppu { lcdc: 0x91, ..Default::default() }`, not default-then-reassign.
- A is the HIGH byte of `af`: `af as u8` is the flag byte. Flag rewrites keep A+Z via `0xFF80` (`0x0080` drops A, `0xFF00` drops Z); CCF must read OLD C via `flag_c()`. Reset AF=0x01B0 sets Z/H/C — never assert "no flags" at reset.
- Pair index 3 is AF in `get_rr`/`set_rr` but SP in `get_rr_sp` — pick the helper that matches.
- Never double-borrow `self` across a bus read (`self.set_r(i, self.imm8(bus))` won't compile) — read the operand into a local; `run()` takes/restores `self.bus` for the same reason.
- RET/CALL/RST read the stack *from* SP (lo@SP, hi@SP+1) — tests place the top at SP=0xFFFC, not 0xFFFE.
- Literal arms inside a guard's range must come first (0xE0/0xF0 LDH before the RET guard `op & 7 == 0`); guards are disjoint by bit pattern (RET `& 7 == 0`, CALL `& 0xC7 == 0xC4`, RST low bits `111`).
- Flag math mixes u8/u16: cast to u16 and parenthesise the LHS — `expr as u16 < x` parses as generic args. Widen before big shifts: `(bank as usize) << 14` (a `u16 << 14` wraps at bank 4).
- PC advances at fetch (1-byte → +1, imm8 → +2, imm16 → +3); reset `cpu.pc = 0x0100` before every `step()` case in a multi-case test.
- Recompute expected AF and addresses by hand; when an assert diff disagrees with your hand-derived list (trap set, VRAM offset), trust the diff. Reviewers reject tests encoding wrong expectations (BIT mask 0x0030, SCF/CCF wiping Z, MBC1 bank 0→0) — a green `verify.sh` then locks in the bug.
- CB reg field 0=B, 1=C, …, 6=(HL), 7=A — `RES 3,B` is 0x98 not 0x99, `RRC C` is 0x09; BIT/RES/SET need both a bit index `(sub>>3)&7` and a reg index `sub&7`. BIT flags: Z = bit clear, H set, N cleared, C preserved.
- LDH: `0xE0`/`0xF0` = port via imm8 (serial capture on 0xE0 writes to 0xFF01/0xFF02); `0xE2`/`0xF2` = port via C.
- `todo!()`'s panic payload is `String`, not `&str` — downcast both in `exhaustive_dispatch`.
- PPU: in-tile pixel is `map_x % 8`, not screen `x % 8`; sprite screen x needs an i16 cast before subtracting; `obp0: 0` maps every colour to white — tests use 0xE4; set up fake VRAM before building the `read` closure; `HEIGHT` is usize vs `ly: u8` — cast.
- Known blocker: cart writes 0x2000–0x5FFF reach `Mbc1::write` (since a92ae4e) and cpu_instrs derails (panics illegal opcode 0x08 at ≥10 frames) — fix by gating MBC1 on cart type (`Header::parse` exists). `instr_timing` runs to `Failed #255`; remaining gap is timing accuracy (CB (HL)=12-vs-16 shortcut in cpu.rs). Raising `--frames` fixes neither.
