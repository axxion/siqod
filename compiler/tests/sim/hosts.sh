#!/bin/bash
# 9.555: the `--sim` goldens (`golden_hashes.txt`) and the interpreter's side of the determinism corpus, run with any compiler command, to compare a host
# (a cross-built compiler under qemu, another machine) with the committed hashes and outputs: the first difference of each program is printed.
#   bash compiler/tests/sim/hosts.sh REPO_ROOT "siq"
#   bash compiler/tests/sim/hosts.sh REPO_ROOT "qemu-aarch64-static -L /usr/aarch64-linux-gnu /path/to/siq-linux-arm64"
R=$1; S=$2
G=$R/compiler/tests/sim/golden_hashes.txt
ok=0; bad=0
while IFS='|' read -r file filter seed want flag; do
  case "$file" in \#*|generator*|"") continue;; esac
  d=$(dirname "$R/$file"); n=$(basename "$file"); flag=${flag%$'\r'}; want=${want%$'\r'}
  out=$(cd "$d" && $S test "$n" --sim ${flag:+--sim-race} --seed "$seed" --filter "$filter" --json 2>&1)
  got=$(echo "$out" | grep -o '"hash":"[0-9a-f]*"' | head -1 | cut -d'"' -f4)
  if [ "$got" = "$want" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "DIFF $file [$filter] seed $seed: got '$got' want $want"; fi
done < "$G"
echo "sim goldens: $ok equal, $bad different"
C=$R/compiler/tests/determinism
cok=0; cbad=0; cskip=0
for p in $C/*.sq; do
  n=$(basename $p .sq)
  if [ -f $C/$n.pin ] || [ ! -f $C/$n.out ]; then cskip=$((cskip+1)); continue; fi
  if grep -q '^test[ "]' $p; then
    got=""
    for sd in 7 8 123; do
      o=$(cd $C && $S test $n.sq --sim --seed $sd --show-output 2>/dev/null | tr -d '\r' | sed -E 's/\([0-9]+ seeds?, [0-9]+ us/(N seeds, M us/')
      got="${got}# seed $sd
${o}
"
    done
    got=$(printf '%s' "$got")
  else
    got=$(cd $C && $S run $n.sq 2>/dev/null | tr -d '\r')
  fi
  if [ "$got" = "$(tr -d '\r' < $C/$n.out)" ]; then cok=$((cok+1)); else cbad=$((cbad+1)); echo "CORPUS DIFF $n, first difference:"; diff <(printf '%s\n' "$got") <(tr -d '\r' < $C/$n.out) | head -4; fi
done
echo "determinism corpus (interpreter output vs golden): $cok equal, $cbad different, $cskip skipped (pinned or no golden)"
