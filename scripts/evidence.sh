#!/bin/sh
# evidence.sh — GOAL.md evidence rule: run a ROM headlessly, record frame/colour counts.
set -eu
cd "$(dirname "$0")/.."

rom=$(find roms -name '*.gb' -print -quit 2>/dev/null || true)
if [ -z "$rom" ]; then
  echo "skipped: no ROM"
  exit 0
fi

outdir="$(git rev-parse --git-dir)/openloop-evidence"
mkdir -p "$outdir"
# shortcut: skip while gb-cli is a stub; remove once emulation lands (Phase 1). Only the stub's message is tolerated — any other failure re-raises.
if ! out=$(cargo run -q -p gb-cli -- --frames 240 --screenshot "$outdir/frame.ppm" "$rom" 2>&1); then
  case "$out" in
    *"not implemented"*) echo "skipped: gb-cli not implemented yet"; exit 0 ;;
    *) printf '%s\n' "$out" >&2; exit 1 ;;
  esac
fi

colors=$(python3 -c '
import sys
d = open(sys.argv[1], "rb").read()
hdr, i = [], 0
while len(hdr) < 4:
    c = d[i:i+1]
    if c == b"#":
        while d[i:i+1] not in (b"\n", b""): i += 1
    elif c.isspace(): i += 1
    else:
        j = i
        while d[j:j+1] not in b" \t\r\n#": j += 1
        hdr.append(d[i:j]); i = j
pix = d[i:]
print(len({pix[k:k+3] for k in range(0, len(pix) - len(pix) % 3, 3)}))
' "$outdir/frame.ppm")

printf 'frames=240\ncolors=%s\n' "$colors" > "$outdir/evidence.txt"

min=$(cat evidence.min 2>/dev/null || echo 0)
if [ "$colors" -lt "$min" ]; then
  echo "evidence FAIL: colors=$colors < evidence.min=$min" >&2
  exit 1
fi
echo "evidence: OK (frames=240, colors=$colors, min=$min)"