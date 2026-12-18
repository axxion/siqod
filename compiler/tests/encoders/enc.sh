# The assembler side of `tests/encoders.rs` (9.693): GNU `as`, `objdump` and `llvm-mc` of the AArch64 and RISC-V cross toolchains.
#   enc.sh asm  a64|rv64 gas|llvm IN OUT    one instruction per line of IN; OUT gets one line per input line: `W hex` (the word), or
#                                           `R` when the assembler refused the line; `warning ...` lines for what it only warned about
#   enc.sh dis  a64|rv64 IN OUT             IN has one hex word per line; OUT gets `index TAB text` per word (objdump, no aliases)
# The scratch directory is made by `mktemp -d` and its files are removed by name.
set -u
mode=$1
arch=$2
if [ "$arch" = a64 ]; then
  P=aarch64-linux-gnu
  M=aarch64
  FLAGS="-march=armv8.5-a+crc"
  DIS="-M no-aliases"
else
  P=riscv64-linux-gnu
  M=riscv:rv64
  FLAGS="-march=rv64g -mno-relax"
  DIS="-M numeric,no-aliases"
fi
d=$(mktemp -d)
cleanup() {
  for f in cur.s cur2.s map map2 err errl rej o.o o.bin in.bin words dis.txt; do rm -f "$d/$f"; done
  rmdir "$d"
}
trap cleanup EXIT
if [ "$mode" = asm ]; then
  tool=$3
  in=$4
  out=$5
  n=$(wc -l < "$in")
  cp "$in" "$d/cur.s"
  seq 1 "$n" > "$d/map"
  : > "$d/rej"
  : > "$out.warn"
  tries=0
  while true; do
    if [ "$tool" = gas ]; then
      "$P-as" $FLAGS -o "$d/o.o" "$d/cur.s" 2> "$d/err"
      st=$?
    else
      llvm-mc -triple=aarch64 -mattr=+v8.5a -filetype=obj -o "$d/o.o" "$d/cur.s" 2> "$d/err"
      st=$?
    fi
    if [ $st -eq 0 ]; then
      grep -i "warning" "$d/err" >> "$out.warn"
      break
    fi
    tries=$((tries + 1))
    if [ $tries -gt 6 ]; then
      echo "too many rounds" >&2
      head -20 "$d/err" >&2
      exit 3
    fi
    if [ "$tool" = gas ]; then
      grep -oE ':[0-9]+: Error' "$d/err" | grep -oE '[0-9]+' > "$d/errl"
    else
      grep -oE '^<stdin>:[0-9]+|^[^ ]*cur.s:[0-9]+' "$d/err" | grep -oE '[0-9]+$' | sort -un > "$d/errl"
    fi
    if [ ! -s "$d/errl" ]; then
      head -20 "$d/err" >&2
      exit 4
    fi
    awk 'NR==FNR{bad[$1]=1;next} !(FNR in bad){print}' "$d/errl" "$d/cur.s" > "$d/cur2.s"
    awk -v rej="$d/rej" 'NR==FNR{bad[$1]=1;next} {if(FNR in bad){print $1 >> rej}else{print $1}}' "$d/errl" "$d/map" > "$d/map2"
    mv "$d/cur2.s" "$d/cur.s"
    mv "$d/map2" "$d/map"
  done
  "$P-objcopy" -O binary -j .text "$d/o.o" "$d/o.bin"
  od -An -v -tx4 -w4 "$d/o.bin" | tr -d ' ' > "$d/words"
  # Rows in the original order: the rejected ones, then the words in the order of the surviving lines.
  awk -v n="$n" 'FILENAME==ARGV[1]{rej[$1]=1;next} FILENAME==ARGV[2]{surv[++k]=$1;next} {w[++m]=$1} END{j=0;for(i=1;i<=n;i++){if(i in rej){print "R"}else{j++;print "W " w[j]}}}' "$d/rej" "$d/map" "$d/words" > "$out"
else
  in=$3
  out=$4
  # Little-endian bytes of each word; `xxd` makes the file at once (a shell loop of `printf` takes minutes for the 100,000-value sweeps).
  if command -v xxd > /dev/null; then
    awk '{print substr($1,7,2) substr($1,5,2) substr($1,3,2) substr($1,1,2)}' "$in" | xxd -r -p > "$d/in.bin"
  else
    while read -r w; do
      printf "$(printf '\\x%s\\x%s\\x%s\\x%s' "${w:6:2}" "${w:4:2}" "${w:2:2}" "${w:0:2}")"
    done < "$in" > "$d/in.bin"
  fi
  "$P-objdump" -D -b binary -m $M $DIS "$d/in.bin" | sed -n '/<.data>:/,$p' | tail -n +2 | awk -F'\t' '{sub(/^ *[0-9a-f]+:/,"",$1); i=NR-1; t=$3; for(k=4;k<=NF;k++){t=t" "$k}; print i "\t" t}' > "$out"
fi
