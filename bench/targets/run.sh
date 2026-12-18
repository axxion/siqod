#!/usr/bin/env bash
# The measurable targets of docs/design.md section 14 (item 5.7), on Linux (the counterpart of run.ps1; run it in WSL or on any Linux).
# Nothing is downloaded. Needs gcc (builds probe.c); `go` and `rustc` are used when present, and said so when not.
#
#   bash bench/targets/run.sh --work DIR --siq PATH_TO_LINUX_SIQ [--sections memory,compile,size,startup] [--runs 7] [--div 1] [--only a,b]
#
# Every number is the minimum of --runs (at least 7) interleaved runs; var is the difference between the minimum of the odd and of the
# even rounds in percent of the minimum (above 10: marked ~, repeat the table). Peak memory is the kernel's ru_maxrss of the child.
set -u
WORK=""; SIQ=""; SECTIONS="memory,compile,size,startup"; RUNS=7; DIV=1; ONLY=""
while [ $# -gt 0 ]; do case "$1" in
  --work) WORK="$2"; shift 2;; --siq) SIQ="$2"; shift 2;; --sections) SECTIONS="$2"; shift 2;;
  --runs) RUNS="$2"; shift 2;; --div) DIV="$2"; shift 2;; --only) ONLY="$2"; shift 2;; *) echo "unknown $1"; exit 2;; esac; done
[ -n "$WORK" ] && [ -n "$SIQ" ] || { echo "usage: run.sh --work DIR --siq PATH [...]"; exit 2; }
[ "$RUNS" -ge 7 ] || { echo "--runs must be at least 7"; exit 2; }
HERE="$(cd "$(dirname "$0")" && pwd)"; REPO="$(cd "$HERE/../.." && pwd)"; AIW="$REPO/bench/ai-written"
mkdir -p "$WORK/bin"; gcc -O2 -o "$WORK/probe" "$HERE/probe.c" || exit 1
PROBE="$WORK/probe"
HAVE_GO=0; command -v go >/dev/null && HAVE_GO=1
HAVE_RUST=0; command -v rustc >/dev/null && HAVE_RUST=1
PROGRAMS="regex_redux:10000000:1 nbody:19000000:1 reverse_complement:140000000:1 spectral_norm:4500:1 k_nucleotide:140000000:1 pidigits:36000:1 fasta:20000000:1 fannkuch_redux:10:0 mandelbrot:3000:1 binary_trees:16:0"
sel() { [ -z "$ONLY" ] && return 0; case ",$ONLY," in *",$1,"*) return 0;; esac; return 1; }
want() { case ",$SECTIONS," in *",$1,"*) return 0;; esac; return 1; }
load() { echo "$(nproc) logical cores, load average $(cut -d' ' -f1-3 /proc/loadavg), $(ps -e --no-headers | wc -l) processes"; }

# run_cases FIELD(1=ms,2=KiB) -- name=command ... ; sets RES_<i> lines "name first min median var"
# the cases run interleaved, RUNS rounds; a case whose var exceeds 10 is repeated once with twice the rounds
run_cases() {
  local field="$1"; shift; local rounds="$RUNS" try
  for try in 1 2; do
    local n=$# i k; local -a names cmds
    names=(); cmds=(); for c in "$@"; do names+=("${c%%=*}"); cmds+=("${c#*=}"); done
    rm -f "$WORK"/s.*; local r
    for ((r = 0; r < rounds; r++)); do
      for ((k = 0; k < n; k++)); do
        $PROBE ${cmds[$k]} | awk -v f="$field" '{print $f}' >> "$WORK/s.$k"
      done
    done
    local bad=0; OUT=()
    for ((k = 0; k < n; k++)); do
      OUT+=("$(awk -v name="${names[$k]}" '{v[NR]=$1} END{
        min=1e30; omin=1e30; emin=1e30; for(i=1;i<=NR;i++){ if(v[i]<min)min=v[i]; if(i%2==1){ if(v[i]<emin)emin=v[i] } else { if(v[i]<omin)omin=v[i] } }
        var=(min>0&&omin<1e29)?100*(omin>emin?omin-emin:emin-omin)/min:0;
        printf "%s|%.2f|%.2f|MED|%.0f", name, v[1], min, var }' "$WORK/s.$k" | sed "s/MED/$(sort -n "$WORK/s.$k" | awk '{a[NR]=$1} END{print a[int((NR+1)/2)]}')/")")
      local vv="${OUT[$k]##*|}"; [ "$vv" -gt 10 ] && bad=1
    done
    if [ $bad = 1 ] && [ $try = 1 ]; then echo "(a minimum varied by more than 10 percent: repeating with $((rounds * 2)) rounds)"; rounds=$((rounds * 2)); continue; fi
    break
  done
}
row() { IFS='|' read -r nm first min med var <<< "$1"; local m=""; [ "$var" -gt 10 ] && m="~"; printf "%s first %s, min %s%s, median %s, var %s%%" "$nm" "$first" "$min" "$m" "$med" "$var"; }

echo "## Run $(date +%Y-%m-%d\ %H:%M) (Linux)"
echo
echo "- siq: \`$($SIQ --version | head -1)\`; gcc: \`$(gcc --version | head -1)\`; go: \`$(if [ $HAVE_GO = 1 ]; then go version; else echo none; fi)\`; rustc: \`$(if [ $HAVE_RUST = 1 ]; then rustc --version; else echo none; fi)\`; runs per number: $RUNS (minimum)"
echo "- repository commit: \`$(git -c safe.directory="*" -C "$REPO" rev-parse --short HEAD 2>/dev/null || echo unknown)\`"
echo "- load before: $(load)"
echo

if want memory; then
  echo "### Memory: peak resident set (MiB, kernel ru_maxrss), programs of bench/ai-written, size divided by $DIV, minimum of $RUNS interleaved runs"
  echo
  echo "| program | N | Siqod MiB | Rust MiB | var % |"; echo "|---|---:|---:|---:|---:|"
  for spec in $PROGRAMS; do
    IFS=: read -r n size sc <<< "$spec"; sel "$n" || continue
    arg=$size; [ "$sc" = 1 ] && arg=$((size / DIV)); [ "$arg" -ge 1 ] || arg=1
    "$SIQ" build "$AIW/$n.sq" -o "$WORK/bin/$n.sq" >/dev/null 2>&1 || { echo "| $n | build failed | | | |"; continue; }
    run_cases 2 "siq=$WORK/bin/$n.sq $arg"
    IFS='|' read -r nm f min med var <<< "${OUT[0]}"
    printf "| %s | %s | %s | %s | %s |\n" "$n" "$arg" "$(awk -v k="$min" 'BEGIN{printf "%.1f", k/1024}')" "no rustc on this host" "$var"
  done
  echo
fi

if want compile; then
  echo "### Compile time (ms): cold = first run, min = minimum of the rest, Siqod (siq check / siq build), gcc -O2, gcc -O0, go build"
  echo
  echo "| program | siq check | siq build | gcc -O2 | gcc -O0 | go build |"; echo "|---|---|---|---|---|---|"
  cp "$HERE/hello.c" "$WORK/hello.c"; mkdir -p "$WORK/gohello"; cp "$HERE/hello.go" "$WORK/gohello/main.go"
  ( cd "$WORK/gohello" && [ -f go.mod ] || go mod init hello >/dev/null 2>&1 )
  hs="$REPO/examples/hello.sq"
  GOARGS=""; GOCASE=""
  if [ $HAVE_GO = 1 ]; then GOCASE="go=env -C $WORK/gohello GOFLAGS=-a go build -o $WORK/bin/hello.go ."; fi
  run_cases 1 "check=$SIQ check $hs" "build=$SIQ build $hs -o $WORK/bin/hello.s" "gccO2=gcc -O2 -o $WORK/bin/hello.c2 $WORK/hello.c" "gccO0=gcc -O0 -o $WORK/bin/hello.c0 $WORK/hello.c" ${GOCASE:+"$GOCASE"}
  line="| hello |"; for o in "${OUT[@]}"; do IFS='|' read -r nm f min med var <<< "$o"; m=""; [ "$var" -gt 10 ] && m="~"; line="$line $(printf '%.0f / %.0f%s' "$f" "$min" "$m") |"; done
  echo "$line"
  echo
  echo "(go build here is \`GOFLAGS=-a\`: no build cache, the nearest to a cold compile of the whole program and its library; with the cache it is a link only.)"
  echo
  for spec in $PROGRAMS; do
    IFS=: read -r n size sc <<< "$spec"; sel "$n" || continue
    run_cases 1 "check=$SIQ check $AIW/$n.sq" "build=$SIQ build $AIW/$n.sq -o $WORK/bin/$n.sq"
    line="| $n |"; for o in "${OUT[@]}"; do IFS='|' read -r nm f min med var <<< "$o"; m=""; [ "$var" -gt 10 ] && m="~"; line="$line $(printf '%.0f / %.0f%s' "$f" "$min" "$m") |"; done
    echo "$line (siq check, siq build; no Rust twin can be built on this host)"
  done
  SELF="${SELFTREE:-$REPO/selfhost}"
  echo
  run_cases 1 "check=env -C $SELF $SIQ check" "build=env -C $SELF $SIQ build -o $WORK/bin/self.siq"
  for o in "${OUT[@]}"; do echo "- compiler, $(row "$o")"; done
  echo
fi

if want size; then
  echo "### Binary size (bytes, Linux x86-64)"
  echo
  echo "| program | Siqod | gcc -O2 (dynamic) | gcc -Os -static -s | go build (default) | go build -ldflags=\"-s -w\" |"; echo "|---|---:|---:|---:|---:|---:|"
  "$SIQ" build "$REPO/examples/hello.sq" -o "$WORK/bin/hello.s" >/dev/null 2>&1
  gcc -O2 -o "$WORK/bin/hello.c2" "$HERE/hello.c"; gcc -Os -static -s -o "$WORK/bin/hello.cs" "$HERE/hello.c"
  gs="-"; gz="-"
  if [ $HAVE_GO = 1 ]; then mkdir -p "$WORK/gohello"; cp "$HERE/hello.go" "$WORK/gohello/main.go"; ( cd "$WORK/gohello" && go build -o "$WORK/bin/hello.go" . && go build -ldflags="-s -w" -o "$WORK/bin/hello.gz" . ); gs=$(stat -c %s "$WORK/bin/hello.go"); gz=$(stat -c %s "$WORK/bin/hello.gz"); fi
  echo "| hello | $(stat -c %s "$WORK/bin/hello.s") | $(stat -c %s "$WORK/bin/hello.c2") | $(stat -c %s "$WORK/bin/hello.cs") | $gs | $gz |"
  for spec in $PROGRAMS; do
    IFS=: read -r n size sc <<< "$spec"; sel "$n" || continue
    "$SIQ" build "$AIW/$n.sq" -o "$WORK/bin/$n.sq" >/dev/null 2>&1 && echo "| $n | $(stat -c %s "$WORK/bin/$n.sq") | - | - | - | - |"
  done
  echo
fi

if want startup; then
  N=$RUNS; [ "$N" -lt 20 ] && N=20; OLD=$RUNS; RUNS=$N
  "$SIQ" build "$REPO/examples/hello.sq" -o "$WORK/bin/hello.s" >/dev/null 2>&1
  gcc -O2 -o "$WORK/bin/hello.c2" "$HERE/hello.c"; gcc -Os -static -s -o "$WORK/bin/hello.cs" "$HERE/hello.c"
  echo "### Startup: fork, exec, exit of hello world (ms, $N interleaved runs)"
  echo
  cases=("siq=$WORK/bin/hello.s" "gcc_dynamic=$WORK/bin/hello.c2" "gcc_static=$WORK/bin/hello.cs")
  [ $HAVE_GO = 1 ] && [ -f "$WORK/bin/hello.go" ] && cases+=("go=$WORK/bin/hello.go")
  run_cases 1 "${cases[@]}"
  for o in "${OUT[@]}"; do echo "- hello, $(row "$o")"; done
  run_cases 2 "${cases[@]}"
  for o in "${OUT[@]}"; do IFS='|' read -r nm f min med var <<< "$o"; echo "- peak KiB, $nm: $min"; done
  RUNS=$OLD; echo
fi
echo "- load at the end: $(load)"
