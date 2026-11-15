#!/bin/sh
# Build the Siqod compiler `siq` from scratch on Linux (x86-64, AArch64) or macOS (Apple Silicon).
#
#   bootstrap/bootstrap.sh            the seed is the pinned seed executable for this system, downloaded from its
#                                     GitHub release and checked against bootstrap/seeds.sha256; without one (or
#                                     offline) the frozen Rust compiler in bootstrap/rust/, built with cargo
#   SIQ_SEED=path bootstrap/bootstrap.sh
#                                     the seed is that executable (looked up in bootstrap/seeds.sha256)
#   SIQ_SEED=rust bootstrap/bootstrap.sh
#                                     the seed is the frozen Rust compiler
#
# The seed compiles the compiler in selfhost/ (stage 1), stage 1 compiles it again (stage 2) and stage 2 once
# more (stage 3). Stage 2 and stage 3 must be the same bytes; the result is installed as bin/siq (or in
# SIQ_INSTALL). A download goes through `gh release download` when GitHub's command line is there (it has the
# credentials a private repository needs), else through curl; SIQ_SEED_REPO names another repository than
# axxion/siqod. Nothing outside the repository is touched.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/selfhost/target/bootstrap"
install="${SIQ_INSTALL:-$root/bin}"
repo="${SIQ_SEED_REPO:-axxion/siqod}"
mkdir -p "$out" "$install"

sha() {
    if command -v sha256sum > /dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

# The name of this system's seed executable in a release.
asset() {
    case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) echo siq-linux-x64 ;;
    Linux-aarch64 | Linux-arm64) echo siq-linux-arm64 ;;
    Darwin-arm64) echo siq-macos-arm64 ;;
    *) echo "" ;;
    esac
}

# The frozen Rust compiler, built with cargo.
rust_seed() {
    echo "seed: the frozen Rust compiler (cargo build --release in bootstrap/rust/)"
    (cd "$root/bootstrap/rust" && cargo build --release --quiet)
    seed="$root/bootstrap/rust/target/release/siq"
}

# Download the file `$1` of the release `$2` as `$3`; fails quietly.
download() {
    rm -f "$3"
    if command -v gh > /dev/null 2>&1 && gh release download "$2" --repo "$repo" --pattern "$1" --output "$3" > /dev/null 2>&1; then
        return 0
    fi
    rm -f "$3"
    command -v curl > /dev/null 2>&1 && curl -fsSL -o "$3" "https://github.com/$repo/releases/download/$2/$1" > /dev/null 2>&1
}

seed=""
if [ "${SIQ_SEED:-}" = "rust" ]; then
    rust_seed
elif [ -n "${SIQ_SEED:-}" ]; then
    seed=$SIQ_SEED
    hash=$(sha "$seed")
    if grep -q "^$hash " "$root/bootstrap/seeds.sha256"; then
        echo "seed: $seed (pinned: $(grep "^$hash " "$root/bootstrap/seeds.sha256" | tr -s ' ' | cut -d' ' -f2-))"
    else
        echo "seed: $seed ($hash, not listed in bootstrap/seeds.sha256)"
    fi
else
    name=$(asset)
    line=""
    if [ -n "$name" ]; then
        line=$(grep -v '^#' "$root/bootstrap/seeds.sha256" | tr -s ' ' | grep " $name " | tail -n 1 || true)
    fi
    if [ -z "$line" ]; then
        echo "no seed executable is pinned for this system in bootstrap/seeds.sha256"
        rust_seed
    else
        want=$(echo "$line" | cut -d' ' -f1)
        tag=$(echo "$line" | cut -d' ' -f3)
        file="$out/seed-$want"
        if [ -f "$file" ] && [ "$(sha "$file")" = "$want" ]; then
            echo "seed: $name of $tag (downloaded before, $want)"
        elif download "$name" "$tag" "$file.part"; then
            got=$(sha "$file.part")
            if [ "$got" != "$want" ]; then
                rm -f "$file.part"
                echo "error: the downloaded $name of $tag has the SHA-256 $got, not $want as bootstrap/seeds.sha256 says" >&2
                exit 1
            fi
            mv "$file.part" "$file"
            echo "seed: $name of $tag (downloaded, $want)"
        else
            rm -f "$file.part"
            echo "could not download $name of $tag from $repo (offline, or no access to the repository)"
            file=""
            rust_seed
        fi
        if [ -n "$file" ]; then
            chmod 755 "$file"
            seed="$file"
        fi
    fi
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
