# NOTES

## Phase 0, increment 1 — lint components
- `rustup component add rustfmt clippy` succeeded; verified: `rustfmt 1.11.0-stable`, `clippy 0.1.100`.
- `./verify.sh` output: `verify: no Cargo.toml yet - nothing to build or test (bootstrap state)` (exit 0).
- No LESSONS.md/HINTS.md present; TOOLS.md confirms lint steps were intentionally absent pre-bootstrap.

## Phase 0, increment 2 — cargo workspace
- `cargo build -p gb-core`: `Compiling gb-core v0.1.0 (/home/openloop/openloop-projects/qwenboy/gb-core)` / `Finished dev profile [unoptimized + debuginfo] target(s) in 0.04s`.
- `./verify.sh` after fix: `verify: OK`. Dead end: a zero-byte `lib.rs` fails `cargo fmt --check` (rustfmt wants a trailing newline) — fixed with `printf '\n'`.

## Phase 0, increment 3 — gb-cli member + .gitignore
- `cargo build --all-targets`: `Compiling gb-cli v0.1.0` / `Finished dev profile ... in 0.09s`; `./verify.sh`: `verify: OK` (exit 0).
- `cargo run -p gb-cli -q` prints `gb-cli 0.1`; `git check-ignore -v roms/` (dir created then removed): `.gitignore:1:/roms/	roms/` — pattern matches.
- Dead end: `git add -A` swept ~70 tracked `target/` build artifacts into the commit — repo tracks `target/` since the workspace commit; unstaged and recommitted only intended files. Consider untracking `/target/` in a later increment. No LESSONS.md/HINTS.md in repo.

## Phase 0, increment 4 — gb-cli arg stub
- `cargo run -p gb-cli -- --frames 60 --screenshot /tmp/f.ppm roms/none.gb` → prints `not implemented`, exit=1. `./verify.sh`: `verify: OK`.
- Manual parse loop, no clap dep; missing/invalid args → usage on stderr, exit 1.
- Dead end: wrote main.rs without trailing newline — `cargo fmt --check` flagged it (same gotcha as increment 2); fixed via `cargo fmt --all`.

## Phase 0, increment 5 — scripts/evidence.sh
- `sh scripts/evidence.sh` → `skipped: no ROM`, exit=0 (no `roms/` yet). `./verify.sh` → `skipped: no ROM` + `verify: OK`, exit=0.
- Run path untestable until a ROM exists (gb-cli still stubs `not implemented`); PPM colour parser checked standalone on a synthetic P6 file → `4` for 4 distinct pixels.
- Dead end: none. `evidence.min` absent → script defaults min to 0 (next increment creates it with `1`).

## Phase 0, increment 6 — evidence.min ratchet
- `evidence.min` created with `1`; NOTES.md header already existed. `./verify.sh` → `skipped: no ROM` + `verify: OK`, exit=0.
- `sh scripts/evidence.sh` → `skipped: no ROM`, exit=0 (no `roms/` yet, so min=1 not yet exercised).

## Phase 0, increment 7 — Blargg test ROMs
- Sources: `L-P/blargg-test-roms` (cpu_instrs.gb, instr_timing.gb), `mattcurrie/dmg-acid2` release v1.0 (dmg-acid2.gb) + repo `img/reference-dmg.png` as `dmg-acid2-reference.png` (160×144). `ls roms/`: all 4 present; `git status --short`: empty; `git check-ignore -v roms/cpu_instrs.gb` → `.gitignore:1:/roms/`.
- `file roms/*.gb` → `Game Boy ROM image: "CPU_INSTRS"/"INSTR_TIMING" [MBC1]`, `"DMG-ACID2" [ROM ONLY]`.
- Dead end/fix: with a ROM present, evidence.sh hit the gb-cli stub (`not implemented`, exit 1) → verify red. Patched evidence.sh to skip only that stub message (any other failure re-raises); remove when emulation lands. `sh scripts/evidence.sh` → `skipped: gb-cli not implemented yet` (exit 0); `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK` (exit 0).

## Phase 1, increment 1 — Bus trait + RamBus
- `cargo test -p gb-core`: `running 3 tests` / `test bus::tests::mirror_a000_bfff ... ok` / `test bus::tests::read_write_ram ... ok` / `test bus::tests::stub_region ... ok` / `test result: ok. 3 passed; 0 failed`.
- `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- Mirror via one range 0xA000–0xDFFF masked `& 0x1FFF` (0xA000 and 0xC000 are both 8 KB-aligned, so both land on the same cells). Stub region read as 0xFD00–0xFE00 (plan's "0xFE00–0xFD00" is inverted); reads 0xFF, writes dropped.
- Dead end: clippy `single_match` failed the 2-arm write `match` under `-D warnings` — switched to `if let`.

## Phase 1, increment 2 — CPU registers + flags + reset
- `cargo test -p gb-core`: `test result: ok. 5 passed; 0 failed` (incl. `cpu::tests::reset_state`, `cpu::tests::flag_helpers`); `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- Reset AF=0x01B0 → lower nibble 0xB0 sets Z/H/C, N clear — first draft of the flag test wrongly asserted "no flags" at reset; fixed before commit.
- Dead end: none. `HINTS.md` absent; LESSONS.md/TOOLS.md followed (explicit `git add`, trailing newline kept via `cargo fmt --all`).

## Phase 1, increment 3 — CPU step() dispatch skeleton + NOP
- `cargo test -p gb-core`: `test result: ok. 6 passed; 0 failed` (incl. new `cpu::tests::nop_advances_pc`); `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- `step(&mut self, bus: &mut impl Bus)`: read opcode @PC, PC+=1, `0x00 => NOP`, everything else `todo!()`. Non-NOP opcodes will need bus writes, so `&mut` from the start.
- Dead end: RamBus can't host opcode tests — writes outside 0xA000–0xDFFF are dropped and reads return 0xFF (0x0100 reads 0xFF, not the stored 0x00). Added a tiny `HashMap`-backed `TestBus` in the cpu tests module instead.

## Phase 1, increment 4 — Loads: LD r,r' / LD r,n / LD rr,nn
- `cargo test -p gb-core`: `test result: ok. 9 passed; 0 failed` (new `ld_rr_nn`, `ld_r_n`, `ld_r_r_prime`); `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- Flags untouched proven: `LD A,0x99` → af `0x01B0`→`0x99B0` (flag byte 0xB0 kept); `LD A,B` → `0x12B0`. `(HL)` operands + HALT (0x76) deliberately left to `todo!()` for later increments.
- Dead ends: (1) `self.set_r(i, self.imm8(bus))` double-borrows self → added `ld_r` helper. (2) `get_r` for A first read `af as u8` — that's the flag byte; A is the HIGH byte of AF; caught by the `LD E,A` assertion. (3) Test bugs, not code bugs: `LD rr,nn` advances PC by 3, and `LD L,H` after `LD H,L` is unobservable (H already overwritten) → swapped in `LD L,D`.

## Phase 1, increment 5 — Memory/port loads: LD (HL),r / LD r,(HL) / LDH
- `cargo test -p gb-core` → `test result: ok. 12 passed; 0 failed` (new `ld_hl_r`, `ld_r_hl`, `ldh`); `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`.
- Flags-untouched proven with distinctive AF=0x99F0/0x42F0 kept across every load; one guard `op @ 0x40..=0x7F if op != 0x76` now routes all (HL) src/dst combos (index 6) through bus read/write — HALT still `todo!()`.
- Dead ends: none new. LDH uses `0xFF00 + n as u16` (a8 unsigned, no wrap concern); TestBus HashMap covers IO addresses fine.

## Phase 1, increment 6 — Stack: PUSH/POP
- `cargo test -p gb-core` → `test result: ok. 13 passed; 0 failed` (new `cpu::tests::push_pop`); `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- PUSH rr/POP rr via one or-pattern pair each (`0xC5|0xD5|0xE5|0xF5`, `0xC1|0xD1|0xE1|0xF1`) with index `(opcode>>4)&3` → BC/DE/HL/AF; new `get_rr`/`set_rr` + `push_rr`/`pop_rr` helpers (sp decrements first, hi byte at higher address). POP AF restores the flag byte too (test: AF 0x99F0 survives push/pop). SP wrap covered: push at SP=0x0001 writes 0x0000 then 0xFFFF.
- Dead ends: none. Or-pattern arms avoid clippy `match_same_arms`; no borrow issues since `get_rr` is immutable and reads happen into locals first.
- [qa] QA-PASS — Phase 1 increment 6 (Stack: PUSH/POP), commit 76ebcd1 | ./verify.sh → "running 13 tests … test cpu::tests::push_pop … ok / test result: ok. 13 passed; 0 failed"; "skipped: gb-cli not implemented yet"; "verify: OK"; exit=0 (matches claims). | Code check: cpu.rs:81-82 or-pattern arms (0xC5|0xD5|0xE5|0xF5 / 0xC1|0xD1|0xE1|0xF1), index (opcode>>4)&3 → BC/DE/HL/AF; push_rr stores hi at higher addr (SP dec first) — correct DMG order, verified by test bytes 0x12@0xFFFD/0x34@0xFFFC. | Test push_pop exercises real step() dispatch via TestBus: AF 0x99F0 survives PUSH/POP AF (flags restored), SP wrap at 0x0001 → writes 0x0000 then 0xFFFF, SP ends 0xFFFF. Goal met, not just green tests.

## Phase 1, increment 7 — Control flow: RET + conditional variants
- `cargo test -p gb-core` → `test cpu::tests::ret_ops ... ok` / `test result: ok. 14 passed; 0 failed`; `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- RET via guard arm `op @ 0xC0..=0xF8 if op & 0x07 == 0` + `cond((op>>3)&7)` (NZ/Z/NC/C/PO/PE/P/M; PO/PE/P/M read the N flag); unconditional 0xC9 its own arm. Flags untouched.
- Dead end: first test draft set SP=0xFFFE and wrote the return addr at 0xFFFD/0xFFFC — RET reads *from SP*, so the top must sit at SP=0xFFFC (as PUSH leaves it); fixed the test, code was right.
- [qa] QA-PASS — Phase 1 increment 7 (RET + conditional variants), commit d444d42 | ./verify.sh → "test cpu::tests::ret_ops ... ok / test result: ok. 14 passed; 0 failed"; "skipped: gb-cli not implemented yet"; "verify: OK"; exit=0 (matches NOTES claims). | cargo test -p gb-core → 14 passed, 0 failed, incl. ret_ops (matches claim). | Code check: cpu.rs 0xC9 own arm + guard `op @ 0xC0..=0xF8 if op & 0x07 == 0` catches exactly the 8 conditional RETs; cond((op>>3)&7) maps NZ/Z/NC/C/PO/PE/P/M correctly (PO/PE/P/M via N flag, DMG-correct); ret() pops lo@SP then hi@SP+1 — matches PUSH layout from increment 6. | ret_ops exercises real step(): taken → PC=0x0300, SP=0xFFFE; skipped → PC=0x0101, SP untouched; flags untouched (af 0x01B0 kept). Goal met, not just green tests.

## Phase 1, increment 8 — Control flow: CALL + conditional variants
- `cargo test -p gb-core` → `test cpu::tests::call_ops ... ok` / `test result: ok. 15 passed; 0 failed`; `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- CALL arms placed *before* the RET guard arm: conditional CALLs (0xC4/0xCC/0xD4/0xDC/0xE4/0xEC/0xF4/0xFC) would otherwise be swallowed by `op @ 0xC0..=0xF8 if op & 0x07 == 0`; guard `op & 0xC7 == 0xC4` matches exactly those 8 (bits 1-0 clear, bit 2 set). Skipped conditional CALL consumes no immediates (PC += 1 only).
- Dead end: `self.call(self.imm16(bus), bus)` double-borrows self (same lesson as `ld_r`) → read target into a local first.
- [qa] QA-PASS — Phase 1 increment 8 (CALL + conditional variants), commit 850f3b7 | - cargo test -p gb-core → "running 15 tests … test cpu::tests::call_ops … ok / test result: ok. 15 passed; 0 failed" (matches NOTES claim). | - ./verify.sh → "skipped: gb-cli not implemented yet" + "verify: OK", exit 0 (matches claim); scripts/evidence.sh same skip line. | - Code check: 0xCD own arm + guard `op @ 0xC0..=0xFC if op & 0xC7 == 0xC4` matches exactly the 8 conditional CALLs; skipped case consumes no immediates (PC += 1 only); call() pushes hi at higher addr (SP dec first, DMG order, consistent with increment-6 PUSH); flags untouched (af 0x01B0 kept in test). Goal met via real step() dispatch, not just green tests. | - Minor note (non-blocking): NOTES says CALL arms must precede the RET guard or conditional CALLs are "swallowed" — actually the RET guard (op & 0x07 == 0, range 0xC0..=0xF8) never matches them anyway; ordering is harmless, not load-bearing.

## Phase 1, increment 9 — Control flow: RST
- `cargo test -p gb-core` → `test cpu::tests::rst_ops ... ok` / `test result: ok. 16 passed; 0 failed`; `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- RST reuses `call()` (1-byte opcode → pushes PC=0x0101, jumps to vector `op & 0x38`); or-pattern arm `op @ (0xC7|0xCF|...|0xFF)` placed after the CALL guard — no conflict since RSTs have low bits 111 (CALL guard wants 0xC4, RET guard wants 000). Flags untouched (af 0x01B0 kept).
- Dead ends: none. `op & 0x38` gives the vector directly (verified: 0xC7→0x00 … 0xFF→0x38).
- [qa] QA-PASS — Phase 1 increment 9 (Control flow: RST), commit 69132bf | ./verify.sh → "test cpu::tests::rst_ops ... ok / test result: ok. 16 passed; 0 failed"; "skipped: gb-cli not implemented yet"; "verify: OK"; exit=0 (matches NOTES claims). | cargo test -p gb-core → 16 passed, 0 failed, incl. rst_ops (matches claim). | Code check: cpu.rs:96 or-pattern (0xC7|0xCF|0xD7|0xDF|0xE7|0xEF|0xF7|0xFF) → call(op & 0x38); vectors 0x00..0x38 correct; RST low bits 111 can't be swallowed by CALL guard (0xC4) or RET guard (000). call() pushes PC=0x0101 hi-at-higher-addr (DMG order). | rst_ops exercises real step() for all 8 vectors: PC=vector, SP=0xFFFC, bytes 0x01@0xFFFD/0xFFFC, af 0x01B0 kept. Goal met, not just green tests.

## Phase 1, increment 10 — 16-bit: INC/DEC rr, ADD HL,rr, LD SP,HL, ADD HL,SP
- `cargo test -p gb-core` → `test cpu::tests::rr16_ops ... ok` / `test result: ok. 17 passed; 0 failed`; `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- Or-pattern arms: INC `0x03|0x13|0x23|0x33`, DEC `0x0B|0x1B|0x2B|0x3B`, ADD HL,rr `0x09|0x19|0x29|0x39` (index `(op>>4)&3`, where 3=SP — new `get_rr_sp` helper since `get_rr` maps 3→AF); `0xF9` own arm. Flags untouched by INC/DEC/LD SP,HL; ADD HL,rr preserves Z, clears N, sets H (carry out of bit 11) / C (carry out of bit 15). No guard-arm conflicts: new opcodes are all <0x40 except 0xF9, which matches neither the RET guard (range ends 0xF8) nor the CALL guard (0xF9 & 0xC7 = 0xC1 ≠ 0xC4) nor RST.
- Dead end: first `add_hl` masked `af & 0x0080` — that drops the A byte (high half of AF), so `LD A`-style value was lost (test caught it: expected 0x99A0, got 0x00A0). Fixed to `af & 0xFF80` (keep A + Z, clear N/H/C nibble).
- [qa] QA-PASS — Phase 1 inc 10 (16-bit INC/DEC rr, ADD HL,rr, LD SP,HL, ADD HL,SP), commit 054127d | ./verify.sh → "running 17 tests … test cpu::tests::rr16_ops ... ok / test result: ok. 17 passed; 0 failed"; "skipped: gb-cli not implemented yet"; "verify: OK", exit 0 (matches NOTES claims). | Code check: cpu.rs:51-56 or-arms INC 0x03|0x13|0x23|0x33, DEC 0x0B|…|0x3B, ADD HL,rr 0x09|…|0x39 with (op>>4)&3 and new get_rr_sp (3=SP); 0xF9 own arm (cpu.rs:88). No guard conflict: RET guard ends 0xF8, 0xF9 & 0xC7 = 0xC1 ≠ 0xC4 (matches NOTES). | add_hl (cpu.rs:210-215): Z preserved, N cleared, H = bit-11 carry, C = bit-15 carry, mask af & 0xFF80 keeps A+Z — the dead-end fix claimed in NOTES is real, and test proves it (af 0x9980 → 0x99A0 on ADD HL,BC). | rr16_ops exercises real step(): INC/DEC wrap (SP 0xFFFF→0, DE 0→0xFFFF), ADD HL,BC/SP/HL/DE flag combos, LD SP,HL leaves af 0x0030 untouched. Goal met, not just green tests.

## Phase 1, increment 11 — 8-bit ALU arithmetic: ADD/ADC
- `cargo test -p gb-core` → `test cpu::tests::add_adc ... ok` / `test result: ok. 18 passed; 0 failed`; `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- One arm `op @ 0x80..=0x8F`: operand = `(HL)` when `op & 7 == 6` else `get_r(op & 7)`; ADC (`op >= 0x88`) feeds the live C flag into `alu_add(n, carry_in)`. Flags: Z = result==0, N cleared, H = nibble-3 carry (incl. carry_in), C = sum > 0xFF.
- Dead ends: two wrong test expectations the code caught — 0x80+0x80 has no H (nibbles 0+0), and 0x7F+0x01 *does* set H (F+1 carries out of bit 3). Also `u8 + u16` doesn't compile in the H expression — cast operands to u16.
- [qa] QA-PASS — Phase 1 inc 11 (8-bit ALU ADD/ADC), commit 9c4d460 | ./verify.sh → "test cpu::tests::add_adc ... ok / test result: ok. 18 passed; 0 failed"; "skipped: gb-cli not implemented yet"; "verify: OK", exit 0 (matches NOTES claims exactly). | Code check: cpu.rs:90-97 arm 0x80..=0x8F, operand (HL) when op&7==6 else get_r, ADC carry_in = op>=0x88 && flag_c(); alu_add (cpu.rs:229-237): Z=result==0, N cleared (mask has no N bit), H = nibble-3 sum incl. carry_in > 0x0F, C = sum > 0xFF — correct DMG semantics. | add_adc test exercises real step() over all 16 opcodes with exact AF asserts, incl. N-set inputs proving N cleared, C-set ADC proving carry_in joins sum/H/C, and the NOTES dead-end cases (0x80+0x80 no H, 0x7F+0x01 sets H) are real test rows. Goal met, not just green tests. | ACCEPTANCE.md: no milestone met by this increment (gb-cli still a stub; milestone 2 "CPU done / cpu_instrs Passed" not attempted) — consistent with project stage, not a claim of this increment.

## Phase 1, increment 12 — 8-bit ALU arithmetic: SUB/SBC
- `cargo test -p gb-core` → `test cpu::tests::sub_sbc ... ok` / `test result: ok. 19 passed; 0 failed`; `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- One arm `op @ 0x90..=0x9F`: operand = `(HL)` when `op & 7 == 6` else `get_r(op & 7)`; SBC (`op >= 0x98`) feeds the live C flag into `alu_sub(n, carry_in)`. Flags: Z = result==0, N SET, H = bit-3 borrow `(a&0xF) < (n&0xF)+carry_in`, C = bit-7 borrow `a < n+carry_in`.
- Dead ends: (1) H/C comparisons mixed u8/u16 → cast operands to u16 (same as ADD). (2) `expr as u16 < ...` parses as generic args, not comparison — parenthesise the LHS `((a & 0x0F) as u16) < ...`.
- [qa] QA-PASS — Phase 1 inc 12 (SUB/SBC), commit 3ece99f | cargo test -p gb-core → "test result: ok. 19 passed; 0 failed", incl. sub_sbc (matches NOTES claim) | ./verify.sh → "skipped: gb-cli not implemented yet" + "verify: OK", exit=0 (matches claim) | Code check: alu_sub sets N=0x40 always; H = (a&0xF) < (n&0xF)+carry_in; C = a < n+carry_in — DMG-correct; all 16 test rows' expected AF recompute by hand and pass (incl. 0x9B H-from-carry_in, 0x95 SUB ignores C, 0x96 (HL) operand). | Goal met via real step() dispatch over all 16 opcodes with exact AF asserts; ACCEPTANCE milestones none met (gb-cli stub), none claimed — consistent.

## Phase 1, increment 13 — 8-bit ALU logic: AND/OR/XOR
- `cargo test -p gb-core` → `test cpu::tests::and_xor_or ... ok` / `test result: ok. 20 passed; 0 failed`; `./verify.sh` → `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- One arm `op @ 0xA0..=0xB7` (CP at 0xB8+ untouched): operand `(HL)` when `op & 7 == 6` else `get_r`; kind by `op >> 4` + bit 3 (`0xA` + `op&8==0` → AND, `0xA` else → XOR, `0xB` → OR). New `alu_logic(result, h)`: Z = result==0, N and C always cleared (mask has neither bit), H set only for AND. 24 test rows cover all 24 opcodes; AND/XOR/OR cases start with N and/or C set to prove both cleared.
- Dead ends: none. `op & 0x08` alone can't distinguish AND from OR (bit 3 clear in both) — need `op >> 4` plus bit 3, or equivalently `op & 0x18`.
- [qa] QA-PASS — Phase 1 inc 13 (ALU AND/OR/XOR, full flags), commit ce57130 | ./verify.sh → "test result: ok. 20 passed; 0 failed"; "skipped: gb-cli not implemented yet"; "verify: OK"; exit 0 (matches NOTES claim exactly). | cargo test -p gb-core and_xor_or → "test cpu::tests::and_xor_or ... ok"; 24 rows cover all opcodes 0xA0–0xB7 via real step(); all expected AFs recompute correctly (AND: Z/H set, N/C cleared; XOR/OR: Z only, N/C/H cleared) — hand-checked. | Code check: cpu.rs arm op @ 0xA0..=0xB7, (HL) when op&7==6, kind via op>>4 + bit 3; alu_logic mask has no N(0x40)/C(0x10) bits → both cleared, H only for AND — DMG-correct. CP (0xB8+) untouched. | ACCEPTANCE.md: no milestone met by this increment (gb-cli stub → evidence "skipped", milestone 2 not attempted); none claimed — consistent.

## Phase 1, increment 14 — 8-bit ALU compare: CP
- Evidence: `./verify.sh` → `test cpu::tests::cp_ops ... ok` / `test result: ok. 21 passed; 0 failed`; `skipped: gb-cli not implemented yet`; `verify: OK`, exit 0.
- One arm `op @ 0xB8..=0xBF` + new `alu_cp(n)`: Z = A==n, N always set, H = bit-3 borrow, C = bit-7 borrow, A unchanged (unlike SUB — result stays in A). 8 test rows cover every flag both ways: Z set/cleared, N set-from-clear, H set/cleared-from-set, C set/cleared-from-set.
- Dead ends: none. No guard conflict (CP range ends 0xB7's arm; RET guard starts 0xC0).
- [qa] QA-PASS — Phase 1 inc 14 (8-bit ALU compare: CP), commit a61aa7d | ./verify.sh → "test result: ok. 21 passed; 0 failed"; "skipped: gb-cli not implemented yet"; "verify: OK"; exit 0 (matches NOTES claim exactly); cargo test -p gb-core cp_ops → "test cpu::tests::cp_ops ... ok". | Code check: cpu.rs arm op @ 0xB8..=0xBF, operand (HL) when op&7==6 else get_r; alu_cp: Z=A==n, N=0x40 always, H=(a&0xF)<(n&0xF), C=a<n, A byte kept — DMG-correct. No guard conflict: next guards start at 0xC0 and the CP arm precedes them. | Tests: 8 rows exercise real step() over all 8 opcodes with exact AF asserts; every expected af hand-recomputed correct; Z set(0xBC/0xBF)/cleared, N set-from-clear, H set(0xB9/0xBE)/cleared-from-set(0xBB), C set(0xB9/0xBA)/cleared-from-set(0xBB/0xBD), PC=0x0101 asserted. | ACCEPTANCE.md: no milestone met by this increment (gb-cli stub → evidence "skipped"); none claimed — consistent with project stage. Goal met, not just green tests.

## Phase 1, increment 15 — 8-bit INC/DEC r: full flag behaviour
- Evidence: `./verify.sh` → `test cpu::tests::inc_dec_r ... ok` / `test result: ok. 22 passed; 0 failed`; `skipped: gb-cli not implemented yet`; `verify: OK`, exit 0.
- One or-pattern arm (16 literals 0x04..0x3D): index `(op>>3)&7` (6 = (HL), read/write via bus), `dec = op & 1`. New `inc_dec_flags(v, r, dec)`: Z = result==0, N set for DEC, H = carry (`v&0xF==0xF`) for INC / borrow (`v&0xF==0`) for DEC, C preserved via mask `af & 0xFF10` (keeps A byte + C bit). 16 test rows cover every flag both ways incl. INC/DEC A writing result into A and (HL) memory round-trip.
- Dead ends: three wrong DEC expectations the test caught — DEC H is set only when the operand's low nibble is 0 (0x01→0x00 no H, but 0x20→0x1F, 0x30→0x2F, 0x40→0x3F all set H). Also `cargo fmt` reformatted the multi-line af expression in the helper — run fmt before verify.
- [qa] QA-PASS — INC/DEC r full flag behaviour, commit 8747576 | ./verify.sh → "test cpu::tests::inc_dec_r ... ok / test result: ok. 22 passed; 0 failed"; "skipped: gb-cli not implemented yet"; "verify: OK"; exit=0 — matches NOTES claim exactly. | Code check: cpu.rs:54-74 or-pattern of all 16 opcodes (0x04..0x3D), index (op>>3)&7 with 6=(HL) bus read/write, dec=op&1; inc_dec_flags (cpu.rs:323-327): Z=result==0, N set for DEC, H = v&0xF==0xF (INC) / v&0xF==0 (DEC), C kept via mask af & 0xFF10 — DMG-correct. | Test inc_dec_r: 16 rows, every flag both ways (Z set/cleared, N set/cleared, H set/cleared, C preserved set/clear), INC/DEC A writes result into A (af 0x3F60 on 0x3D proves A byte updated before flags), (HL) round-trip asserted; all expected AFs hand-recomputed correct; real step() dispatch. | ACCEPTANCE.md: no milestone met by this increment (gb-cli stub → evidence "skipped", milestone 2 not attempted) — none claimed, consistent.

## Phase 1, increment 16 — Jumps: JP, JR, JP HL
- `cargo test -p gb-core jump_ops` → `test cpu::tests::jump_ops ... ok` / `test result: ok. 1 passed; 0 failed`; `./verify.sh` → `test result: ok. 23 passed; 0 failed` + `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- Three arms: `0xC3` (JP nn, target via imm16 into a local first per the double-borrow lesson), `0x18` (JR: `imm8() as i8`, `pc.wrapping_add(e as u16)` — PC already past opcode+imm, so the offset lands correctly; backward and 0xFFFF→0x0000 wrap covered), `0xE9` (JP HL). All flags untouched (af 0x99F0 asserted after each). Unconditional jumps are always taken — the "not-taken" half of the plan line belongs to the next increment (conditional JP/JR).
- Dead ends: none. No guard conflicts: 0xC3&7=3 (not RET's 000, not CALL's 0xC4), 0x18/0xE9 match no existing arm.
- [qa] ./verify.sh → "running 23 tests … test cpu::tests::jump_ops ... ok / test result: ok. 23 passed; 0 failed"; "skipped: gb-cli not implemented yet"; "verify: OK", exit 0 (matches NOTES exactly). | cargo test -p gb-core jump_ops → "test cpu::tests::jump_ops ... ok / 1 passed; 0 failed" (matches claim). | Code check: cpu.rs:173-181 — JP nn (0xC3, imm16 copied to local first per double-borrow lesson), JR (0x18, imm8 as i8 + wrapping_add past opcode+imm), JP HL (0xE9); no guard conflicts (0xC3&7=3 ≠ RET's 0; RST/CALL or-patterns exclude 0xC3/0x18/0xE9). | Tests exercise real step(): forward 0x0207, backward 0x0300, zero-wrap 0xFFFF→0x0003, JP HL→0x1234, af 0x99F0 untouched — behavior changes observed, not a vacuous check. "Not-taken" paths honestly deferred to conditional-jump increment (unconditional jumps are always taken). | ACCEPTANCE.md milestone 2 (cpu_instrs "Passed") not met — gb-cli still stub, consistent with claims (none made).

## Phase 1, increment 17 — Conditional JP/JR: taken/not-taken paths
- Evidence: `cargo test -p gb-core cond_jumps` → `test cpu::tests::cond_jumps ... ok` / `test result: ok. 1 passed; 0 failed`; `./verify.sh` → `test result: ok. 24 passed; 0 failed` + `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- Two or-pattern arms: JP cc,nn (0xC2/0xCA/0xD2/0xDA) and JR cc,e8 (0x20/0x28/0x30/0x38), condition via `cond((opcode >> 3) & 3)`. Imm is consumed unconditionally — not-taken PC is already past opcode+imm, so no extra add (JP not-taken lands at +3, JR at +2). Flags untouched.
- Out-of-plan bug fix: conditional CALL (0xC4/0xCC/0xD4/0xDC/0xE4/0xEC/0xF4/0xFC) did NOT consume imm16 when not taken (skipped → PC+1 only, executing imm bytes as opcodes — wrong on DMG). Fixed by hoisting `imm16` out of the `if`; `call_ops` skip assertion updated 0x0101 → 0x0103 and still green.
- Dead ends: literal or-pattern arms (`0xC2 | 0xCA | ...`) don't bind `op` — compile error E0425; use `opcode` like the PUSH/POP arms (or `op @ (...)` binding like RST).
- [qa] QA-PASS — Phase 1 inc 17 (conditional JP/JR taken/not-taken + conditional CALL imm fix), commit 3be82e2 | ./verify.sh → "test result: ok. 24 passed; 0 failed" + "skipped: gb-cli not implemented yet" + "verify: OK", exit 0 (matches NOTES). | cargo test -p gb-core cond_jumps → "test cpu::tests::cond_jumps ... ok / 1 passed; 0 failed"; call_ops also green. | Code check: cpu.rs:184-194 or-arms 0xC2|0xCA|0xD2|0xDA and 0x20|0x28|0x30|0x38 with cond((opcode>>3)&3); imm consumed unconditionally (not-taken JP→0x0103, JR→0x0202/0x0602 asserted); af untouched. CALL fix real: imm16 hoisted out of the if (cpu.rs:162-167), call_ops skip asserts PC=0x0103 and passes. | Tests exercise real step() for all 8 JP/JR opcodes, taken AND not-taken (NZ/Z/NC/C each direction) — behaviour change observed, not vacuous. ACCEPTANCE.md milestone 2 (cpu_instrs "Passed") not met — gb-cli stub, none claimed; consistent.

## Phase 1, increment 18 — CB-prefix rotates: RLCA/RRCA/RLA/RRA
- Evidence: `cargo test -p gb-core cb_rotates` → `test cpu::tests::cb_rotates ... ok` / `test result: ok. 1 passed; 0 failed`; `./verify.sh` → `test result: ok. 25 passed; 0 failed` + `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- One arm `0xCB` reads the sub-opcode: 0x07 RLCA / 0x0F RRCA / 0x17 RLA / 0x1F RRA (accumulator only — generic RLC/RRC/RL/RR r left for a later increment, not in this plan line). Z/N/H always cleared; C = bit rotated out; old C rotates in for RLA/RRA. 8 test rows cover C in/out both ways and Z cleared on zero results (0x00 → 0x00).
- Dead ends: none. `a << 1` on u8 silently drops the high bit (no overflow panic) — fine for rotate math.
- [qa] QA-PASS — Phase 1 inc 18 (CB-prefix RLCA/RRCA/RLA/RRA), commit 4a9ebb3. | ./verify.sh → "test result: ok. 25 passed; 0 failed" + "skipped: gb-cli not implemented yet" + "verify: OK", exit 0 — matches NOTES exactly. | cargo test -p gb-core cb_rotates → "test cpu::tests::cb_rotates ... ok / 1 passed; 0 failed" — matches claim. | Code check: cpu.rs:205-217 arm 0xCB, sub 0x07/0x0F/0x17/0x1F; Z/N/H cleared, C = rotated-out bit, old C rotates in for RLA/RRA — DMG-correct. | Tests: 8 rows, exact AF + PC=0x0102 asserts over real step(); all expected AFs hand-recomputed correct; behavior observed, not vacuous. ACCEPTANCE.md milestone 2 not met (gb-cli stub) — none claimed, consistent.

## Phase 1, increment 19 — CB-prefix shifts: SLA/SRA/SRL/SWAP
- Evidence: `cargo test -p gb-core cb_shifts` → `test cpu::tests::cb_shifts ... ok` / `test result: ok. 1 passed; 0 failed`; `./verify.sh` → `test result: ok. 26 passed; 0 failed` + `skipped: gb-cli not implemented yet` + `verify: OK`, exit 0.
- CB arm split: `0x20..=0x3F` shifts on register r (idx = sub & 7, 6 = (HL) via bus read/write), rest stays accumulator rotates. Z = result==0, N/H cleared, C = shifted-out bit; SRA keeps the sign bit; SWAP = rotate_right(4) (clippy `manual_rotate` rejected the nibble-shift form). A byte only rewritten when r == A.
- Dead ends: first test run failed on my own wrong expectation — SLA B with B=0x40 gives C=0 (bit 7 of 0x40 is 0), not 1; switched the row to B=0xC0 so the C-set path is actually exercised.
