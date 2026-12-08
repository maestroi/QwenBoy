# ACCEPTANCE — DMG emulator (per GOAL.md)

## 1. Targets
- Deliverables: Rust lib crate `gb-core`, headless CLI `gb-cli`, desktop frontend crate (SDL2 window, 60 fps pacing). First two exist; desktop crate absent as of writing [known].
- roms/cpu_instrs.gb — Blargg's CPU instruction test ROM; header "CPU_INSTRS", MBC1, 512 Kbit [known].
- roms/instr_timing.gb — Blargg's instruction-timing test ROM; header "INSTR_TIMING", MBC1, 256 Kbit [known].
- roms/dmg-acid2.gb — Matt Currie's PPU test (scrolling acid2 image); header "DMG-ACID2", ROM-only, 256 Kbit [known].
- roms/tobudx.gb — the target game; header "TOBUDX", MBC1+RAM+BATT, 2 Mbit [known]. GOAL.md names "Tobu Tobu Girl" (MIT/CC) but names no file; identity of tobudx.gb with that exact release is not verified here [unsure].
- Scripted button presses are the only input the goal names; which buttons, when, are unspecified [unsure].

## 2. Milestones in order (observable behaviour only)
1. Evidence pipeline is real: `sh scripts/evidence.sh` prints `evidence: OK (frames=240, colors=N, min=M)`; `.git/openloop-evidence/frame.ppm` opens as an image of the game screen; `evidence.txt` records frames/colors. While gb-cli is a stub it prints "skipped" — that is NOT success [known].
2. CPU done: all opcodes; cpu_instrs serial output prints "Passed" [known]. Check: run gb-cli on roms/cpu_instrs.gb, capture serial output, expect "Passed". GOAL.md does not define how serial is exposed [unsure].
3. Memory map + cartridge: MBC1 ROMs boot; tobudx.gb (battery RAM per its header) gets past boot [known header facts]. Check: evidence.sh on tobudx.gb yields a non-blank frame.
4. Timers/interrupts: the game keeps running and never freezes; no further visible behaviour is specified [unsure].
5. PPU done: dmg-acid2 final frame matches roms/dmg-acid2-reference.png (160x144) [known]. Check: compare frame.ppm to the reference image; GOAL.md sets no tolerance or method [unsure].
6. Joypad: scripted presses visibly change the game state [known goal].
7. Frontends: CLI --screenshot and a terminal mode [known]; SDL2 desktop window shows the game at ~60 fps pacing [known].
8. Tobu Tobu Girl playable: boots -> title screen -> scripted presses -> gameplay screen, with real script output pasted into NOTES.md [known]. Title/gameplay appearance is documented nowhere in the repo [unsure]; compare against real game footage.
9. Audio last, accuracy not required [known]; only observable claim: some sound is produced.

## 3. Ground truth outside the code
- Known pass criteria: cpu_instrs -> "Passed" on serial [known, GOAL.md]; dmg-acid2 -> matches reference image [known, GOAL.md]; instr_timing -> GOAL.md states no pass text or criterion [unsure].
- roms/dmg-acid2-reference.png: 160x144, 2-bit grayscale PNG [known, `file` output]; per NOTES.md copied from mattcurrie/dmg-acid2 v1.0 img/reference-dmg.png, Blargg ROMs from L-P/blargg-test-roms [known as NOTES.md claims, not independently re-verified].
- Documented values: evidence.min = 1 today (ratchet floor, raise never lower) [known]; fixed 240 frames; outputs at .git/openloop-evidence/frame.ppm and evidence.txt [known, scripts/evidence.sh].
- roms/ is git-ignored (.gitignore: /roms/); committing any ROM fails acceptance [known].
- NOTES.md claims alone prove nothing, per GOAL.md's own evidence rule [known].