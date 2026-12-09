# LESSONS — qwenboy playbook

## Where things live
- Workspace `Cargo.toml`: `gb-core` (lib) + `gb-cli` (bin); `gb-core/src/lib.rs` declares `bus`, `cartridge`, `cpu`, `interrupts`, `ppu`, `timer`.
- `gb-core/src/bus.rs` — `Bus` trait (`read`/`write`/`tick`); `RamBus` (RAM 0xA000–0xDFFF mirrored `& 0x1FFF`, VRAM, HRAM; OAM/IO stubs read 0xFF / drop writes); `RomBus` (cart via `Mbc1`, timer 0xFF04–0xFF07, IF 0xFF0F, IE 0xFFFF, rest → RamBus; cart-RAM 0x6000–0x7FFF dropped). Region constants `CART_*`/`VRAM_*`/`IO_*`/`HRAM_*`.
- `gb-core/src/cpu.rs` (~2560 lines — don't read whole; `grep -n` for the arm/helper): `Cpu` owns `bus: Option<Box<dyn Bus>>`; `step(&mut self, bus: &mut dyn Bus) -> u32` returns cycles; `run(max_steps)` polls interrupts, steps, ticks the bus; reset PC=0x0100, AF=0x01B0, SP=0xFFFE; EI sets `ime_pending`, consumed at next step's top. Only `todo!()` left: the 10 illegal bytes 0x08/0x10/0xD3/0xD9/0xDB/0xDD/0xE3/0xEB/0xED/0xFD.
- `gb-core/src/timer.rs` — `Timer` (div/tima/tma/tac, `pub overflow`), `tick(cycles)`. `cartridge.rs` — `Header::parse`, `Mbc1` read/write (RAM-mode banking is a shortcut). `interrupts.rs` — `Interrupts { iflags, ienable }`, `IF_TIMER`; dispatch lives in `Cpu::poll_interrupts` (called from `run()`). `ppu.rs` — registers + LCDC decode + 160×144 RGB frame buffer; NOT wired into bus/CLI yet.
- `gb-cli/src/main.rs` — `--frames N <rom>` runs `RomBus` + `run(frames * 70_224)`, prints serial; `--screenshot` prints `not implemented`, exit 1 (evidence.sh tolerates only this message until the PPU lands).
- `scripts/evidence.sh` + `evidence.min` (ratchet, currently `1`); `roms/` is git-ignored: cpu_instrs, instr_timing, dmg-acid2 (+ reference PNG), tobudx — never commit.
- Docs: `GOAL.md`, `PLAN.md` (ordered increments), `NOTES.md` (append-only history), `ACCEPTANCE.md`. `TOOLS.md` is stale (bootstrap-era) — ignore it.

## Commands that work
- `./verify.sh` — the gate: build → test → `fmt --check` → `clippy -D warnings` → evidence.sh; expect `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0, until the PPU screenshot lands.
- `cargo test -p gb-core [name]`, `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo build --all-targets`.
- ROM runs need `--release`: `cargo run -q --release -p gb-cli -- --frames 1000 roms/cpu_instrs.gb` — debug mode times out; release does ~40M steps/s.

## Conventions
- Work `PLAN.md` one small increment at a time — bundled increments time out (the 23-opcode batch, the gb-cli boot, milestone runs).
- Paste real evidence output into `NOTES.md` before marking done; ratchets never loosened (`evidence.min`, `exhaustive_dispatch` trap lists).
- Tests live inline (`#[cfg(test)] mod tests`); opcode tests use the `HashMap` `TestBus` in `cpu.rs` tests, not `RamBus` (RamBus drops writes outside RAM, so code at PC 0x0100 never comes back).
- Commit `Cargo.lock` with manifest changes; `git add` explicit paths.

## Mistakes and dead ends
- Never `git add -A`: `target/` is tracked. Every `.rs` must end with a newline or `cargo fmt --check` fails — run `cargo fmt --all` before verifying.
- clippy `-D warnings`: two-arm `match` → `if let` (`single_match`); or-patterns avoid `match_same_arms`; SWAP must be `rotate_right(4)`; a bare literal or-pattern arm can't bind (E0425) — use `opcode` or `op @ (...)`; `#[derive(Default)]` avoids `new_without_default`; struct test cases use `Ppu { lcdc: 0x91, ..Default::default() }`, not default-then-reassign (`field_reassign_with_default`).
- A is the HIGH byte of `af`: `af as u8` is the flag byte. Flag rewrites keep A+Z via `0xFF80` (`0x0080` drops A, `0xFF00` drops Z) — SCF/CCF/CPL keep Z; CCF must read OLD C via `flag_c()`. Reset AF=0x01B0 sets Z/H/C — never assert "no flags" at reset.
- Pair index 3 is AF in `get_rr`/`set_rr` but SP in `get_rr_sp` — pick the helper that matches.
- Never double-borrow `self` across a bus read (`self.set_r(i, self.imm8(bus))` won't compile) — read the operand into a local; `run()` takes/restores `self.bus` for the same reason.
- RET/CALL/RST read the stack *from* SP (lo@SP, hi@SP+1) — tests place the top at SP=0xFFFC, not 0xFFFE.
- Guard arms are disjoint by bit pattern (RET `op & 7 == 0`, CALL `op & 0xC7 == 0xC4`, RST low bits `111`), but literal arms inside a guard's range must come first (0xE0/0xF0 LDH before the RET guard).
- Flag math mixes u8/u16: cast to u16 and parenthesise the LHS — `expr as u16 < x` parses as generic args. Widen before big shifts: `(bank as usize) << 14` (a `u16 << 14` wraps at bank 4).
- PC advances at fetch (1-byte → +1, imm8 → +2, imm16 → +3); reset `cpu.pc = 0x0100` before every `step()` case in a multi-case test.
- Recompute expected AF by hand; when an assert diff disagrees with your hand-derived trap list, trust the diff.
- Reviewers reject changes whose tests encode wrong expectations (BIT mask 0x0030, SCF/CCF wiping Z, MBC1 bank 0→0) — a green `verify.sh` then locks in the bug.
- CB: reg field 0=B, 1=C, …, 6=(HL), 7=A — `RES 3,B` is 0x98 not 0x99, `RRC C` is 0x09; BIT/RES/SET need both a bit index `(sub>>3)&7` and a reg index `sub&7`. BIT flags: Z = bit clear, H set, N cleared, C preserved.
- LDH: `0xE0`/`0xF0` = port via imm8 (serial capture on `0xE0` writes to 0xFF01/0xFF02); `0xE2`/`0xF2` = port via C.
- `todo!()`'s panic payload is `String`, not `&str` — downcast both in `exhaustive_dispatch`.
- `cpu_instrs` never printed `Passed` (57 bytes identical at 200/1000/4000 frames) — raising `--frames` alone won't fix it. `instr_timing` prints `Failed #255`; remaining gap is timing accuracy (CB (HL)=12-vs-16 shortcut in cpu.rs).
- MBC1 switchable bank: remap bank 0→1 before `<< 14` (boot `rom_bank_low=0` must read bank 1).