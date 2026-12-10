#!/bin/bash
# Runs the executables of a wave under qemu (called by run.py through WSL, under flock): wsl_run.sh QEMU ROOT
# ROOT/<batch>/prog.bin is run as `prog.bin START` from the first seed of ROOT/<batch>/range, again after each program that
# ends the run; out.N, err.N and st.N (status, 124 for a timeout) are written next to it.
Q=$1
ROOT=$2
for d in "$ROOT"/*/; do
  [ -f "$d/range" ] || continue
  read first last < "$d/range"
  last=$(echo "$last" | tr -d '\r')
  start=$first
  while [ "$start" -le "$last" ]; do
    timeout 120 "$Q" "$d/prog.bin" "$start" > "$d/out.$start" 2> "$d/err.$start"
    st=$?
    echo "$st" > "$d/st.$start"
    k=$(grep -a '^#[0-9]*$' "$d/out.$start" | tail -1 | tr -d '#')
    if [ "$st" = 0 ] && [ "$k" = "$last" ]; then break; fi
    if [ -z "$k" ] || [ "$k" -lt "$start" ]; then k=$start; fi
    start=$((k + 1))
  done
done
