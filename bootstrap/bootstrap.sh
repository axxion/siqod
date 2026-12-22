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
# SIQ_INSTALL). When the sources have moved past what the seed can build, the seed first builds the commits that
# bootstrap/chain.sha256 names after its own (docs/verification.md, "The trust chain"), each with the compiler
# before it, and the last of them builds stage 1; that reads the commits from git, so it needs their history. A download goes through `gh release download` when GitHub's command line is there (it has the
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
    from_rust=1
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
from_rust=""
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

# The commits the chain builds after the compiler with the SHA-256 `$1` (after the newest seed release when the
# chain does not list it): what a compiler has to build, one after the other, to reach the sources of today.
links() {
    grep -v '^#' "$root/bootstrap/chain.sha256" | awk -v name="$(asset)" -v hash="$1" '
        $2 == name { n++; commit[n] = $1; if ($3 == hash) at = n; if ($4 != "-") released = n }
        END { if (!at) at = released; for (i = at + 1; i <= n; i++) print commit[i] }'
}

# The seed refused the sources: build the links of the chain that follow it; `$last` is the compiler of the last one.
bridge() {
    last=$seed
    commits=$(links "$(sha "$seed")")
    [ -n "$commits" ] || return 1
    for commit in $commits; do
        short=$(echo "$commit" | cut -c1-9)
        echo "bridge: $short of bootstrap/chain.sha256"
        dir="$out/bridge-$short"
        rm -rf "$dir"
        mkdir -p "$dir"
        if ! git -C "$root" archive --format=tar -o "$dir/tree.tar" "$commit" selfhost; then
            echo "error: git cannot read $commit, which the seed needs on the way to these sources: a shallow clone (git fetch --unshallow) or a source archive without history" >&2
            exit 1
        fi
        tar -xf "$dir/tree.tar" -C "$dir" || exit 1
        (cd "$dir/selfhost" && "$last" build -o "$dir/siq" > "$dir/log" 2>&1) || { cat "$dir/log"; exit 1; }
        chmod 755 "$dir/siq"
        last="$dir/siq"
    done
}

# A seed named by a relative path is still found from the other directories.
case "$seed" in
/*) ;;
*/*) seed="$(pwd)/$seed" ;;
esac
cd "$root/selfhost"
if ! "$seed" build -o "$out/stage1" > "$out/seed.log" 2>&1; then
    if [ -z "$from_rust" ]; then
        echo "the seed cannot build these sources: building the commits of bootstrap/chain.sha256 that follow it"
    fi
    if [ -n "$from_rust" ] || ! bridge; then
        cat "$out/seed.log"
        if [ -n "$from_rust" ]; then
            echo "the frozen Rust compiler cannot build these sources in one step: sh bootstrap/verify-chain.sh --tree does the whole chain"
        fi
        exit 1
    fi
    cd "$root/selfhost"
    "$last" build -o "$out/stage1" > /dev/null 2>&1 || { "$last" build -o "$out/stage1"; exit 1; }
fi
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
