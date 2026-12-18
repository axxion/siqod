#!/bin/sh
# Rebuild the chain of compilers from the frozen Rust compiler and compare every link with bootstrap/chain.sha256 (Linux, macOS).
#
#   bootstrap/verify-chain.sh                  verify every link, this system's asset of each (stops at the first divergence)
#   bootstrap/verify-chain.sh --all-targets    also cross-build the other three assets of every link
#   bootstrap/verify-chain.sh --upto 2         only links 0 to 2
#   bootstrap/verify-chain.sh --tree           after the chain, build the working tree's selfhost/ with the last link
#   bootstrap/verify-chain.sh --add COMMIT     build COMMIT with the last link and print its lines for chain.sha256 (and seeds.sha256)
#                                              (--from-rust: with the frozen Rust compiler; --patch NAME: stage 1 from the tree with bootstrap/bridge/NAME)
#
# What it is (docs/verification.md, "The trust chain"): link 0 is the frozen Rust compiler (bootstrap/rust, built with cargo)
# compiling `selfhost/` of a commit it still understands; every later link is the compiler of the previous link compiling
# `selfhost/` of the next commit of the manifest. A link is three stages as in bootstrap.sh: stage 1 (the previous link
# compiles the commit), stage 2 (stage 1 compiles it), stage 3 (stage 2 compiles it); stage 2 must equal stage 3 and stage 3 is
# the link, its SHA-256 must be the one recorded. The sources are read from git (`git archive COMMIT selfhost`), so the history
# must be there (a shallow clone cannot do it). No pinned seed executable is used: the pins in seeds.sha256 are only compared
# with what the chain makes. Nothing is downloaded; cargo is run offline (the Rust compiler has no dependencies).
#
# Environment: SIQ_CHAIN_DIR (the work directory, default selfhost/target/chain), CARGO_TARGET_DIR (where cargo builds).
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
manifest="$root/bootstrap/chain.sha256"
pins="$root/bootstrap/seeds.sha256"
work="${SIQ_CHAIN_DIR:-$root/selfhost/target/chain}"
upto=-1
cross=0
tree=0
add=""
add_from=prev
add_patch=-
while [ $# -gt 0 ]; do
    case "$1" in
    --upto) upto=$2; shift ;;
    --all-targets) cross=1 ;;
    --tree) tree=1 ;;
    --add) add=$2; shift ;;
    --from-rust) add_from=rust ;;
    --patch) add_patch=$2; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
    esac
    shift
done
mkdir -p "$work"

sha() {
    if command -v sha256sum > /dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

fail() {
    echo "DIVERGENCE: $*"
    exit 1
}

# The asset of this system.
case "$(uname -s)-$(uname -m)" in
Linux-x86_64) host_asset=siq-linux-x64 ;;
Linux-aarch64 | Linux-arm64) host_asset=siq-linux-arm64 ;;
Darwin-arm64) host_asset=siq-macos-arm64 ;;
*) echo "no seed asset is defined for this system"; exit 2 ;;
esac
# Asset name and the --target that makes it.
assets="siq-windows-x64.exe:windows siq-linux-x64:linux siq-linux-arm64:linux-arm64 siq-macos-arm64:macos"

# run DIR COMPILER ARGS...: print the output only when it fails.
run() {
    rundir=$1; shift
    log="$work/last.log"
    if ! (cd "$rundir" && "$@") > "$log" 2>&1; then
        head -n 40 "$log"
        fail "$* failed"
    fi
}

# The distinct commits of the manifest, in order.
commits=$(grep -v '^#' "$manifest" | grep . | awk '{ if ($1 != last) print $1; last = $1 }')
count=$(echo "$commits" | wc -l | tr -d ' ')
[ "$count" -gt 0 ] || fail "chain.sha256 has no links"

# extract COMMIT DIR: only `selfhost/`, which holds everything the compiler needs (the library is generated into it).
extract() {
    rm -rf "$2"
    mkdir -p "$2"
    git -C "$root" archive --format=tar "$1" selfhost | tar -x -C "$2" || fail "git cannot read $1 (a shallow clone, or a commit that is not in this repository)"
}

# link SEED COMMIT NAME CROSS: three stages; sets stage3 and writes `hash ASSET` lines to $work/NAME/got.
link() {
    seed=$1; commit=$2; name=$3; withcross=$4; patch=${5:--}
    dir="$work/$name"
    extract "$commit" "$dir"
    src="$dir/selfhost"
    first="$src"
    if [ "$patch" != "-" ]; then
        # Stage 1 is built from the tree with a bridge patch (bootstrap/bridge): the few lines that an older compiler refuses, and
        # that mean the same to the compiler of the commit. Stage 2 and 3 compile the commit as it is, so the result is the commit's own.
        extract "$commit" "$dir-patched"
        first="$dir-patched/selfhost"
        git -c core.autocrlf=false -c core.eol=lf apply --unsafe-paths -p1 "--directory=$dir-patched" "$root/bootstrap/bridge/$patch" || fail "$name ($commit): the bridge patch $patch does not apply"
    fi
    run "$first" "$seed" build -o "$dir/stage1"
    run "$src" "$dir/stage1" build . -o "$dir/stage2"
    run "$src" "$dir/stage2" build . -o "$dir/stage3"
    h1=$(sha "$dir/stage1"); h2=$(sha "$dir/stage2"); h3=$(sha "$dir/stage3")
    printf '    stage 1 %s\n    stage 2 %s\n    stage 3 %s\n' "$h1" "$h2" "$h3"
    [ "$h2" = "$h3" ] || fail "$name ($commit): stage 2 and stage 3 differ, the compiler does not reproduce itself"
    echo "$h3 $host_asset" > "$dir/got"
    if [ "$withcross" = 1 ]; then
        for pair in $assets; do
            a=${pair%%:*}; t=${pair##*:}
            [ "$a" = "$host_asset" ] && continue
            run "$src" "$dir/stage2" build . -o "$dir/$a" --target "$t"
            echo "$(sha "$dir/$a") $a" >> "$dir/got"
        done
    fi
    stage3="$dir/stage3"
}

# Link 0's compiler: the frozen Rust one.
rust_compiler() {
    echo "link 0 is built by the frozen Rust compiler (cargo build --release in bootstrap/rust/)"
    (cd "$root/bootstrap/rust" && cargo build --release --quiet --offline)
    rust_bin="${CARGO_TARGET_DIR:-$root/bootstrap/rust/target}/release/siq"
}

if [ -n "$add" ]; then
    # What the maintainer runs for a new bridge or a new seed release: the last link of the chain must be at hand (verify first).
    seed="$work/link$((count - 1))/stage3"
    [ -x "$seed" ] || fail "run verify-chain.sh first: $seed is the last link of the chain and is not built"
    commit=$(git -C "$root" rev-parse "$add^{commit}")
    if [ "$add_from" = rust ]; then rust_compiler; seed=$rust_bin; fi
    link "$seed" "$commit" add 1 "$add_patch"
    # The four files under the names of a release, ready to upload (nothing is uploaded here).
    mkdir -p "$work/add/release"
    for pair in $assets; do
        a=${pair%%:*}
        if [ "$a" = "$host_asset" ]; then cp "$work/add/stage3" "$work/add/release/$a"; else cp "$work/add/$a" "$work/add/release/$a"; fi
        chmod +x "$work/add/release/$a"
    done
    echo "release files: $work/add/release (check them with bootstrap/verify-seed.sh that-directory $commit)"
    echo
    echo "# lines for bootstrap/chain.sha256 (the last field: the seed tag, or - for a link that is no release):"
    for pair in $assets; do
        a=${pair%%:*}
        echo "$commit  $a  $(grep " $a\$" "$work/add/got" | cut -d' ' -f1)  -  $add_from  $add_patch"
    done
    echo "# lines for bootstrap/seeds.sha256 (TAG is seed-DATE-SHORTCOMMIT of the release):"
    for pair in $assets; do
        a=${pair%%:*}
        echo "$(grep " $a\$" "$work/add/got" | cut -d' ' -f1)  $a  TAG"
    done
    exit 0
fi

if [ "$upto" -ge 0 ] && [ "$upto" -lt $((count - 1)) ]; then last=$upto; else last=$((count - 1)); fi
rust_compiler
compiler=""
started=$(date +%s)
k=0
for commit in $commits; do
    [ "$k" -le "$last" ] || break
    row=$(grep "^$commit " "$manifest" | head -n 1)
    tag=$(echo "$row" | awk '{print $4}')
    from=$(echo "$row" | awk '{print ($5 == "" ? "prev" : $5)}')
    patch=$(echo "$row" | awk '{print ($6 == "" ? "-" : $6)}')
    echo "link $k  $(echo "$commit" | cut -c1-9)  $([ "$tag" != "-" ] && echo "$tag" || echo '(bridge, no release)')  built by $([ "$from" = rust ] && echo 'the frozen Rust compiler' || echo "link $((k - 1))")$([ "$patch" != "-" ] && echo ", stage 1 from the tree with $patch")"
    if [ "$from" = rust ]; then seed=$rust_bin; else seed=$compiler; fi
    [ -n "$seed" ] || fail "link $k: chain.sha256 says it is built by the previous link, and there is none"
    link "$seed" "$commit" "link$k" "$cross" "$patch"
    while read -r h a; do
        want=$(grep "^$commit " "$manifest" | awk -v a="$a" '$2 == a { print $3 }')
        [ -n "$want" ] || fail "link $k: chain.sha256 has no line for $a"
        [ "$want" = "$h" ] || fail "link $k ($commit), $a
    recorded $want
    rebuilt  $h
  every link before it ($([ "$k" -gt 0 ] && echo "0 to $((k - 1))" || echo none)) matched"
        echo "    $a  $want  matches"
        if [ "$tag" != "-" ]; then
            pinned=$(grep -v '^#' "$pins" | awk -v a="$a" -v t="$tag" '$2 == a && $3 == t { print $1 }')
            if [ -n "$pinned" ] && [ "$pinned" != "$h" ]; then
                fail "link $k ($tag), $a
    seeds.sha256 pins $pinned
    the chain builds $h"
            fi
        fi
    done < "$work/link$k/got"
    [ "$tag" = "-" ] || echo "    seeds.sha256 agrees"
    compiler="$stage3"
    k=$((k + 1))
done
echo "chain verified: links 0 to $last rebuilt from the frozen Rust compiler, every hash as recorded ($(($(date +%s) - started)) s)"

if [ "$tree" = 1 ]; then
    # The working tree's selfhost/ with the last link: the same three stages as bootstrap.sh, so the result is what the tree builds today.
    dir="$work/tree"
    mkdir -p "$dir"
    src="$root/selfhost"
    run "$src" "$compiler" build -o "$dir/stage1"
    run "$src" "$dir/stage1" build . -o "$dir/stage2"
    run "$src" "$dir/stage2" build . -o "$dir/stage3"
    for n in 1 2 3; do echo "tree stage $n: $(sha "$dir/stage$n")"; done
    [ "$(sha "$dir/stage2")" = "$(sha "$dir/stage3")" ] || fail "the working tree: stage 2 and stage 3 differ"
    echo "the working tree builds from the chain, and its compiler reproduces itself"
fi
