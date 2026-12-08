# Goal

Build a Game Boy (DMG) emulator in Rust, as a library crate plus a headless CLI and a desktop frontend crate.

Evidence rule (most important): nothing counts as working because a test passes or a note says so. Before any emulation work, create scripts/evidence.sh and run it from verify.sh. It must run a ROM headlessly for a fixed number of frames, save the final frame as a binary PPM to "$(git rev-parse --git-dir)/openloop-evidence/frame.ppm", write the result line to .../evidence.txt, and fail if the frame has fewer distinct colours than the number in evidence.min (a ratchet: raise it, never lower it). Never mark a rendering or input increment done without pasting real output of that script into NOTES.md.

Test ROMs (use these as ground truth): Blargg's cpu_instrs (serial output must print "Passed"), then instr_timing, then dmg-acid2 (frame must match the reference image). Put ROMs under roms/ (git-ignored); do not commit ROMs.

Target game: an open-source Game Boy game with a permissive licence, "Tobu Tobu Girl" (MIT/CC). It must boot, show its title screen, and be playable (a headless run with scripted button presses must show the gameplay screen, with the frame evidence above).

Order: 1) CPU, all opcodes, cpu_instrs passing. 2) Memory map and cartridge (MBC1 first, then what the target game needs). 3) Timers and interrupts. 4) PPU: background, window, sprites, then dmg-acid2. 5) Joypad input. 6) Frontends: --screenshot and a terminal mode in the CLI, then a desktop window (SDL2) with 60 fps pacing. 7) Audio last, accuracy is not required.
Keep every increment small: one function or one file.

Evidence rule (most important): nothing counts as working because a test passes or a note says so. Before any feature work, create scripts/evidence.sh and run it from verify.sh. It must run the program on a known input, save a result image/text into "$(git rev-parse --git-dir)/openloop-evidence/" (frame.ppm and evidence.txt), and fail when the result is worse than the number in evidence.min (a ratchet: raise it, never lower it). Never mark an increment done without pasting real output of that script into NOTES.md. Test ROMs and game ROMs live in roms/ (git-ignored); never commit them.
