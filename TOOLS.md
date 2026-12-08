# TOOLS.md

Stack per GOAL.md: a Game Boy (DMG) emulator in **Rust** — a library crate,
a headless CLI crate, and an SDL2 desktop frontend crate. The repo is currently
in bootstrap state: only `GOAL.md` exists, no `Cargo.toml` or code yet.

## Toolchain

| Tool | Needed version | Present here |
|------|----------------|--------------|
| rustc / cargo | stable (any recent; 1.100.1 installed) | yes, `~/.cargo/bin` |
| rustfmt (`cargo fmt`) | component `rustfmt` | **no** — `rustup component add rustfmt` |
| clippy (`cargo clippy`) | component `clippy` | **no** — `rustup component add clippy` |
| SDL2 (`sdl2-config`) | for the desktop frontend crate only | **no** — install when frontend work starts |

## Commands

```sh
cargo build --all-targets      # build lib + CLI (+ frontend once it exists)
cargo test                     # test runner
cargo fmt --all -- --check     # formatter check
cargo clippy --all-targets -- -D warnings   # linter
cargo run -p <cli-crate> -- ...              # run the CLI (once it exists)
```

`verify.sh` runs: build → test → fmt check → clippy (lint steps are skipped
automatically when the component isn't installed) → `scripts/evidence.sh` if
present.

## Gotchas

- **Empty repo**: no `Cargo.toml` yet, so `verify.sh` exits 0 with a note.
  It starts failing for real (and catching real failures) as soon as code lands.
- **ROMs**: test ROMs (Blargg `cpu_instrs`, `instr_timing`, `dmg-acid2`) and the
  target game (Tobu Tobu Girl) go under `roms/`, which must be git-ignored;
  never commit ROMs. No `.gitignore` exists yet — add one when `roms/` is created.
- **Evidence rule (GOAL.md)**: `scripts/evidence.sh` must run a ROM headlessly,
  write `frame.ppm` + `evidence.txt` into `$(git rev-parse --git-dir)/openloop-evidence/`,
  and fail below the `evidence.min` ratchet. `verify.sh` invokes it once it exists.
- rustfmt/clippy missing here is intentional for the bootstrap; install them
  before relying on the lint steps in CI or a real review.
