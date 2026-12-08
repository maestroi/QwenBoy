# PLAN

Ordered increments toward GOAL.md. Each `- [ ]` is one focused change (~10 min): one file, one test, or one script run. Verify hint in parens. Phase order follows GOAL.md: CPU → memory/MBC → timers → PPU → joypad → frontends → audio.

## Phase 0 — Bootstrap + evidence harness (before any emulation code)

- [x] Install lint components: `rustup component add rustfmt clippy`. (verify: `cargo fmt --version && cargo clippy --version`)
- [x] Create cargo workspace: root `Cargo.toml` with `[workspace]` and member `gb-core` (lib). (verify: `cargo build -p gb-core`)
- [x] Add member `gb-cli` (bin, `main.rs` prints `gb-cli 0.1`); add `/roms/` to a new `.gitignore`. (verify: `cargo build --all-targets && ./verify.sh`)
- [x] `gb-cli` arg stub: parse `--frames N --screenshot PATH <rom>`, print `not implemented` and exit 1. (verify: `cargo run -p gb-cli -- --frames 60 --screenshot /tmp/f.ppm roms/none.gb` exits 1)
- [x] `scripts/evidence.sh`: run `gb-cli --frames 240 --screenshot frame.ppm <rom>`, write `evidence.txt` (frame count, distinct-colour count) into `$(git rev-parse --git-dir)/openloop-evidence/`, exit 1 if colours < `evidence.min`, exit 0 with "skipped: no ROM" if the ROM is absent. (verify: `sh scripts/evidence.sh` exits 0 skipped)
- [x] Create `evidence.min` containing `1` (ratchet: raise, never lower) and `NOTES.md` with a header. (verify: `./verify.sh` runs the evidence script and passes)
- [x] Download Blargg test ROMs (`cpu_instrs`, `instr_timing`, `dmg-acid2` + its reference image) into `roms/` (git-ignored). (verify: `ls roms/` shows the ROMs; `git status` shows none of them)

## Phase 1 — CPU (GOAL step 1)

- [x] `gb-core/src/bus.rs`: `Bus` trait (`read`/`write` u8 by address) + `RamBus` (8 KB RAM, mirrors 0xA000–0xBFFF, 0xFE00–0xFD00 region stubbed). (verify: unit test read/write/mirror)
- [x] `gb-core/src/cpu.rs`: registers PC/SP/AF/BC/DE/HL, flag helpers (z/n/h/c), reset state (PC=0x0100, AF=0x01B0, SP=0xFFFE). (verify: unit test reset state)
- [x] `gb-core/src/cpu.rs`: `step()` dispatch skeleton with NOP. (verify: unit test — NOP advances PC)
- [x] Loads: `LD r,r'`, `LD r,n`, `LD rr,nn` — flags untouched. (verify: unit tests per group)
- [x] Memory/port loads: `LD (HL),r`, `LD r,(HL)`, `LDH` (`LD (a8),A` / `LD A,(a8)`) — flags untouched. (verify: unit tests per group)
- [x] Stack: `PUSH`/`POP`. (verify: unit tests)
- [x] Control flow: `RET` including conditional variants. (verify: unit test)
- [x] Control flow: `CALL` including conditional variants. (verify: unit test)
- [x] Control flow: `RST`. (verify: unit test)
- [x] 16-bit: `INC/DEC rr`, `ADD HL,rr`, `LD SP,HL`, `ADD HL,SP`. (verify: unit tests)
- [x] 8-bit ALU arithmetic: `ADD/ADC` — full flag behaviour incl. H and C. (verify: unit tests covering every flag transition)
- [x] 8-bit ALU arithmetic: `SUB/SBC` — full flag behaviour incl. H and C. (verify: unit tests covering every flag transition)
- [x] 8-bit ALU logic: `AND/OR/XOR` — full flag behaviour. (verify: unit tests covering every flag transition)
- [x] 8-bit ALU compare: `CP` — full flag behaviour. (verify: unit tests covering every flag transition)
- [x] `INC/DEC r` — full flag behaviour. (verify: unit tests covering every flag transition)
- [x] Jumps: `JP`, `JR`, `JP HL` — taken/not-taken paths. (verify: unit tests)
- [x] Conditional `JP`/`JR` — taken/not-taken paths. (verify: unit tests)
- [x] CB-prefix rotates: `RLCA/RRCA/RLA/RRA`. (verify: unit tests)
- [x] CB-prefix shifts: `SLA/SRA/SRL/SWAP`. (verify: unit tests)
- [x] CB-prefix `BIT`: add one arm `sub @ 0x40..=0x7F` to the `0xCB` branch of `step()` in `gb-core/src/cpu.rs` (~line 207; read only that arm) — Z = bit clear, N cleared, H set, C preserved (rejection cause: failed attempt's mask forced C=1 and tests encoded it — NOTES.md Phase 1 inc 19). (verify: unit test `cb_bit` — C preserved with C set and cleared, Z both ways)
- [x] CB-prefix `RES`: add one arm `sub @ 0x80..=0xBF` to the `0xCB` branch of `step()` in `gb-core/src/cpu.rs` — clear bit in r/(HL), flags untouched. (verify: unit test `cb_res` — result written, flags untouched)
- [ ] CB-prefix `SET`: add one arm `sub @ 0xC0..=0xFF` to the `0xCB` branch of `step()` in `gb-core/src/cpu.rs` — set bit in r/(HL), flags untouched. (verify: unit test `cb_set` — result written, flags untouched)
- [ ] Misc opcodes: `DAA`. (verify: unit test)
- [ ] Misc opcodes: `CPL/CCF/SCF/HALT/EI/DI`. (verify: unit test)
- [ ] Exhaustive dispatch test: every byte 0x00–0xFF and every 0xCB byte dispatches (illegal opcodes trap with `todo!`). (verify: unit test iterating the opcode table)
- [ ] Wire CPU to `Bus`: `Cpu::new(bus)`, `run()` loop, HALT stops. (verify: unit test — RAM program loops incrementing a byte)
- [ ] Collect serial writes (0xFF01/0xFF02) during `run()`. (verify: unit test — serial output captured)
- [ ] `gb-cli` runs a ROM on `RamBus` for N frames and prints collected serial output. Put `roms/cpu_instrs.gb` in place; run it. (verify: serial prints `Passed`; paste real output into NOTES.md)
- [ ] Run `roms/instr_timing.gb` the same way. (verify: `Passed`; paste output into NOTES.md)

## Phase 2 — Memory map + cartridge (GOAL step 2)

- [ ] `gb-core/src/cartridge.rs`: parse ROM header (title @0x134, cartridge type @0x147, ROM/RAM sizes, entry point). (verify: unit test with synthetic header bytes)
- [ ] MBC1 write decode in `cartridge.rs`: RAM enable (0x0000–0x1FFF), ROM bank low bits (0x2000–0x3FFF), RAM/ROM bank high bits (0x4000–0x5FFF). (verify: unit test)
- [ ] MBC1 banked read mapping in `cartridge.rs`. (verify: unit test switching banks on a fake multi-bank ROM)
- [ ] Full memory map constants (VRAM 0x8000, cart, IO, HRAM) wired into `Bus` with cartridge attached. (verify: unit test — cart reads via bus return banked bytes)

## Phase 3 — Timers + interrupts (GOAL step 3)

- [ ] `gb-core/src/timer.rs`: DIV tick + TIMA increments on DIV falling edge. (verify: unit tests)
- [ ] Timer overflow: TMA reload on overflow, overflow raises IF timer bit. (verify: unit tests)
- [ ] `gb-core/src/interrupts.rs`: IF/IE registers. (verify: unit test)
- [ ] EI delay slot: interrupts enabled one instruction after EI. (verify: unit test)
- [ ] Interrupt dispatch in CPU `run()`: jump to vector, clear IF; halt-wakes-on-interrupt. (verify: unit test — scheduled interrupt runs its handler)

## Phase 4 — PPU (GOAL step 4)

- [ ] `gb-core/src/ppu.rs`: registers, LCDC decode, 160×144 RGB frame buffer. (verify: unit test)
- [ ] PPU STAT mode machine (0 VBLANK / 1 pixel / 2 OAM / 3) driven by a dot clock. (verify: unit test — mode transitions at scanline boundaries)
- [ ] Minimal render pass: solid colour from BGP. (verify: unit test — frame buffer filled with BGP colour)
- [ ] `gb-cli --screenshot` writes binary PPM (P6). (verify: run any ROM; `scripts/evidence.sh` now produces `frame.ppm` + `evidence.txt`)
- [ ] Background: tile fetch with signed/unsigned addressing. (verify: unit test)
- [ ] Background: tilemap @0x9800. (verify: unit test — synthetic tilemap renders expected pixels)
- [ ] Background: SCX/SCY scroll + LCDC bg enable + BGP palette. (verify: unit test)
- [ ] Window: WX/WY, internal window line counter, LCDC window enable. (verify: unit test)
- [ ] Sprites: OAM scan (≤10/line) + 8×8 render. (verify: unit test with synthetic OAM)
- [ ] Sprites: 8×16 size support. (verify: unit test)
- [ ] Sprites: X-flip. (verify: unit test)
- [ ] Sprites: bg-behind-sprite priority (colour 0) + OBP0/OBP1. (verify: unit test)
- [ ] Run `roms/dmg-acid2.gb`; compare final frame to the reference image (pixel-exact or per the ROM's documented tolerance). (verify: paste real diff output into NOTES.md; raise `evidence.min` to the frame's actual distinct-colour count)

## Phase 5 — Joypad (GOAL step 5)

- [ ] Joypad: P1 @0xFF00 select (buttons vs d-pad) + key matrix read. (verify: unit test select/read)
- [ ] `gb-cli` accepts a scripted input file (`frame:key` lines). (verify: CLI replay drives a test pattern)

## Phase 6 — Frontends (GOAL step 6)

- [ ] Refactor `scripts/evidence.sh` to call `gb-cli --screenshot` (single code path). (verify: `./verify.sh` still passes, evidence files regenerated)
- [ ] CLI terminal mode `--term`: render frame as ANSI half-block cells, paced at 60 fps with sleep. (verify: run manually on a ROM; frame visible and paced)
- [ ] Install SDL2 (`sdl2-config` present). (verify: `sdl2-config --version`)
- [ ] New workspace member `gb-sdl`: SDL2 window that opens. (verify: `cargo build -p gb-sdl`; window opens manually)
- [ ] `gb-sdl` render loop: blit frame texture, paced at 60 fps. (verify: run manually; frame visible and paced)
- [ ] Download Tobu Tobu Girl (MIT/CC) into `roms/` (git-ignored). (verify: `ls roms/` shows it; `git status` shows none of them)
- [ ] Boot Tobu Tobu Girl in `gb-sdl` and screenshot the title screen. (verify: title screen visible; paste evidence output into NOTES.md; raise `evidence.min`)
- [ ] Playable: scripted button presses (start/jump) via the CLI input file produce a gameplay frame that differs pixel-wise from the title frame. (verify: paste real evidence output into NOTES.md; raise `evidence.min`)

## Phase 7 — Audio (GOAL step 7, last; accuracy not required)

- [ ] `gb-core/src/apu.rs`: two square channels (freq/length/envelope) + volume control. (verify: unit tests for frequency + envelope math)
- [ ] `gb-core/src/apu.rs`: `sample()` returns i16 mix of the channels. (verify: unit test)
- [ ] CPU writes to 0xFF1x/0xFF2x feed the APU. (verify: CLI run stays silent-but-correct)
