#!/bin/sh
# Build the Siqod compiler `siq` from scratch on Linux or macOS.
#
#   bootstrap/bootstrap.sh            the seed is the Rust compiler in compiler/, built with cargo
#   SIQ_SEED=path bootstrap/bootstrap.sh
#                                     the seed is that executable (checked against bootstrap/seeds.sha256)
#
# The seed compiles the compiler in selfhost/ (stage 1), stage 1 compiles it again (stage 2) and stage 2 once
# more (stage 3). Stage 2 and stage 3 must be the same bytes; the result is installed as bin/siq (or in
# SIQ_INSTALL). Nothing outside the repository is touched.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/selfhost/target/bootstrap"
install="${SIQ_INSTALL:-$root/bin}"
mkdir -p "$out" "$install"

sha() {
    if command -v sha256sum > /dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

if [ -n "${SIQ_SEED:-}" ]; then
    seed=$SIQ_SEED
    hash=$(sha "$seed")
    if grep -q "^$hash " "$root/bootstrap/seeds.sha256"; then
        echo "seed: $seed (pinned: $(grep "^$hash " "$root/bootstrap/seeds.sha256" | cut -d' ' -f3-))"
    else
        echo "seed: $seed ($hash, not listed in bootstrap/seeds.sha256)"
    fi
else
    echo "seed: the Rust compiler (cargo build --release in compiler/)"
    (cd "$root/compiler" && cargo build --release --quiet)
    seed="$root/compiler/target/release/siq"
fi

cd "$root/selfhost"
"$seed" build -o "$out/stage1" > /dev/null 2>&1 || { "$seed" build -o "$out/stage1"; exit 1; }
for n in 1 2; do
    next=$((n + 1))
    "$out/stage$n" build . -o "$out/stage$next" > /dev/null 2>&1 || { "$out/stage$n" build . -o "$out/stage$next"; exit 1; }
done
for n in 1 2 3; do
    echo "stage $n: $(sha "$out/stage$n")"
done
if ! cmp -s "$out/stage2" "$out/stage3"; then
    echo "error: stage 2 and stage 3 differ: the compiler does not reproduce itself" >&2
    exit 1
fi
if cmp -s "$out/stage1" "$out/stage2"; then
    echo "stage 1 = stage 2 = stage 3"
else
    echo "stage 2 = stage 3 (stage 1 differs: the seed generates other code)"
fi
rm -f "$install/siq"
cp "$out/stage3" "$install/siq"
chmod 755 "$install/siq"
echo "installed $install/siq"
