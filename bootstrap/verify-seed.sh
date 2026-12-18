#!/bin/sh
# Check a set of seed executables (the assets of a `seed-*` release, or the ones a maintainer is about to publish) against
# the manifests and the source commit, with nothing but the files and this repository (Linux, macOS).
#
#   bootstrap/verify-seed.sh DIR [COMMIT]
#
# DIR holds the assets under the names of the release (siq-windows-x64.exe, siq-linux-x64, siq-linux-arm64, siq-macos-arm64;
# any subset). For each file present:
#   1. its SHA-256 is looked up in bootstrap/seeds.sha256 (a published seed) and in bootstrap/chain.sha256 (the chain);
#      without COMMIT a file must be listed in both, and both must name the same commit (the tag is read from git);
#      with COMMIT (a release not published yet) the file must be in neither, or in both with that commit;
#   2. `git archive` of selfhost/ of the commit is the source;
# then, with the asset of this system present (it runs here), the whole of it is rebuilt:
#   3. the seed of this system compiles selfhost/ of the commit and must write itself (a seed is stage 3 of its commit, so a
#      compiler built from it reproduces it: stage 4 = stage 3);
#   4. the same compiler writes every other asset present with `--target` and the bytes must equal the files.
# Exit status 0 only when every check passes. Nothing is downloaded or changed; the work happens in SIQ_CHAIN_DIR
# (default selfhost/target/chain).
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
work="${SIQ_CHAIN_DIR:-$root/selfhost/target/chain}"
[ $# -ge 1 ] || { echo "usage: bootstrap/verify-seed.sh DIR [COMMIT]"; exit 2; }
dir=$1
commit_arg=${2:-}
pins="$root/bootstrap/seeds.sha256"
chain="$root/bootstrap/chain.sha256"
case "$(uname -s)-$(uname -m)" in
Linux-x86_64) host_asset=siq-linux-x64 ;;
Linux-aarch64 | Linux-arm64) host_asset=siq-linux-arm64 ;;
Darwin-arm64) host_asset=siq-macos-arm64 ;;
*) echo "no seed asset is defined for this system"; exit 2 ;;
esac
assets="siq-windows-x64.exe:windows siq-linux-x64:linux siq-linux-arm64:linux-arm64 siq-macos-arm64:macos"
failed=0
bad() { echo "FAIL: $*"; failed=$((failed + 1)); }
ok() { echo "ok:   $*"; }
sha() {
    if command -v sha256sum > /dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

found=0
commits=""
for pair in $assets; do
    a=${pair%%:*}
    [ -f "$dir/$a" ] || continue
    found=$((found + 1))
    h=$(sha "$dir/$a")
    tag=$(grep -v '^#' "$pins" | awk -v a="$a" -v h="$h" '$1 == h && $2 == a { print $3 }' | head -n 1)
    link=$(grep -v '^#' "$chain" | awk -v a="$a" -v h="$h" '$2 == a && $3 == h { print $1 }' | head -n 1)
    if [ -z "$commit_arg" ]; then
        [ -n "$tag" ] || { bad "$a ($h) is not pinned in bootstrap/seeds.sha256"; continue; }
        [ -n "$link" ] || { bad "$a ($h) is not in bootstrap/chain.sha256"; continue; }
        tag_commit=$(git -C "$root" rev-parse "$tag^{commit}" 2> /dev/null) || { bad "the tag $tag is not in this repository (git fetch --tags)"; continue; }
        [ "$tag_commit" = "$link" ] || { bad "$a: the tag $tag is $tag_commit, the chain says $link"; continue; }
        commits="$commits $link"
        ok "$a $h is pinned for $tag and is link $(echo "$link" | cut -c1-9) of the chain"
    else
        full=$(git -C "$root" rev-parse "$commit_arg^{commit}")
        if [ -n "$tag" ] || [ -n "$link" ]; then
            [ "$link" = "$full" ] || { bad "$a ($h) is listed, but not for $full"; continue; }
            ok "$a $h is link $(echo "$full" | cut -c1-9) of the chain"
        else
            ok "$a $h (not listed yet: a release being prepared for $(echo "$full" | cut -c1-9))"
        fi
        commits="$commits $full"
    fi
done
[ "$found" -gt 0 ] || { echo "no asset of a seed release in $dir"; exit 2; }
[ "$(echo $commits | tr ' ' '\n' | sort -u | wc -l | tr -d ' ')" -le 1 ] || bad "the files belong to different commits: $commits"

if [ "$failed" -eq 0 ] && [ -f "$dir/$host_asset" ]; then
    c=$(echo $commits | cut -d' ' -f1)
    w="$work/verify-seed"
    rm -rf "$w"
    mkdir -p "$w"
    git -C "$root" archive --format=tar "$c" selfhost | tar -x -C "$w"
    seed="$dir/$host_asset"
    [ -x "$seed" ] || chmod +x "$seed" 2> /dev/null || true
    if ! (cd "$w/selfhost" && "$seed" build . -o "$w/rebuilt") > "$w/log" 2>&1; then
        head -n 20 "$w/log"; bad "the seed cannot build selfhost/ of $c"
    elif [ "$(sha "$w/rebuilt")" = "$(sha "$seed")" ]; then
        ok "the seed of this system compiles selfhost/ of $(echo "$c" | cut -c1-9) into its own bytes"
    else
        bad "the seed compiles selfhost/ of $(echo "$c" | cut -c1-9) into other bytes ($(sha "$w/rebuilt")), it is not stage 3 of that commit"
    fi
    chmod +x "$w/rebuilt" 2> /dev/null
    for pair in $assets; do
        a=${pair%%:*}; t=${pair##*:}
        [ "$a" = "$host_asset" ] && continue
        [ -f "$dir/$a" ] || continue
        if ! (cd "$w/selfhost" && "$w/rebuilt" build . -o "$w/$a" --target "$t") > "$w/log" 2>&1; then
            bad "cannot cross-build $a"
        elif [ "$(sha "$w/$a")" = "$(sha "$dir/$a")" ]; then
            ok "$a is what the compiler writes for --target $t"
        else
            bad "$a differs from what the compiler writes for --target $t ($(sha "$w/$a"))"
        fi
    done
elif [ "$failed" -eq 0 ]; then
    echo "note: the asset of this system ($host_asset) is not in $dir, so the files were checked against the manifests only"
fi
[ "$failed" -eq 0 ] || { echo "$failed check(s) FAILED"; exit 1; }
echo "all checks passed"
