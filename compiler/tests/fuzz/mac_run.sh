#!/bin/bash
# Runs the executables of a wave on macOS (run.py sends this script to `bash -s ROOT` over ssh): the same loop as wsl_run.sh,
# natively. macOS has no `timeout`: a watchdog kills a run after 120 seconds.
ROOT=$1
for d in "$ROOT"/*/; do
  [ -f "$d/range" ] || continue
  read first last < "$d/range"
  last=$(echo "$last" | tr -d '\r')
  start=$first
  while [ "$start" -le "$last" ]; do
    "$d/prog.bin" "$start" > "$d/out.$start" 2> "$d/err.$start" &
    pid=$!
    ( sleep 120; kill -9 $pid 2>/dev/null ) &
    dog=$!
    wait $pid
    st=$?
    kill $dog 2>/dev/null
    [ "$st" = 137 ] && st=124
    echo "$st" > "$d/st.$start"
    k=$(grep -a '^#[0-9]*$' "$d/out.$start" | tail -1 | tr -d '#')
    if [ "$st" = 0 ] && [ "$k" = "$last" ]; then break; fi
    if [ -z "$k" ] || [ "$k" -lt "$start" ]; then k=$start; fi
    start=$((k + 1))
  done
done
