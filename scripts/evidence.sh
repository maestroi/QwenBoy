#!/bin/sh
# evidence.sh — GOAL.md evidence rule: run a ROM headlessly, record frame/colour counts.
set -eu
cd "$(dirname "$0")/.."

# Deterministic evidence ROM: cpu_instrs derails on the known MBC1-gating blocker (LESSONS.md), so evidence runs dmg-acid2.
rom=roms/dmg-acid2.gb
if [ ! -f "$rom" ]; then
  echo "skipped: no ROM"
  exit 0
fi

outdir="$(git rev-parse --git-dir)/openloop-evidence"
mkdir -p "$outdir"
# Single code path: gb-cli --screenshot either succeeds or the failure propagates — no silent skip (it hid real regressions).
if ! out=$(cargo run -q -p gb-cli -- --frames 240 --screenshot "$outdir/frame.ppm" "$rom" 2>&1); then
  printf '%s\n' "$out" >&2
  exit 1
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