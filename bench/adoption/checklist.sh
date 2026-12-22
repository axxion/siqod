#!/bin/sh
# The day-one tooling checklist (item 9.124): what a new user's first hour needs, on a fresh `siq new` package.
#     sh bench/adoption/checklist.sh path/to/siq
# Each row is `ok`, `open: <item>` (a task in docs/tasks.md), `not planned` or `deferred`. A row that fails prints `FAIL` with the
# command's output and the script exits 1. Offline: nothing is fetched; the registry is a directory in the scratch folder.
set -u
[ $# -eq 1 ] || { echo "usage: sh bench/adoption/checklist.sh path/to/siq" >&2; exit 2; }
case $1 in
    /*|?:*) siq=$1 ;;
    *) siq=$(pwd)/$1 ;;
esac
repo=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d "${SIQOD_TEST_TMP:-${TMPDIR:-/tmp}}/checklist.XXXXXX") || exit 2
trap 'rm -rf "$work"' EXIT
failed=0

# row NAME COMMAND...: the command's status decides.
row() {
    name=$1
    shift
    if "$@" >"$work/out" 2>&1; then
        echo "ok    $name"
    else
        echo "FAIL  $name: $*"
        sed 's/^/      /' "$work/out"
        failed=1
    fi
}
# The last command's output holds TEXT.
says() { grep -q -- "$1" "$work/out"; }
want() { says "$1" || { echo "FAIL  $2: the output does not hold '$1'"; sed 's/^/      /' "$work/out"; failed=1; }; }

cd "$work" || exit 2
row "new package" "$siq" new app
cd app || exit 1
row "format" "$siq" fmt --check src/main.sq
row "check" "$siq" check
row "test" "$siq" test
row "build" "$siq" build -o app.exe
row "run" "$siq" run
want "Hello" "run"

# The MCP handshake and the corpus, over standard input and output.
mcp() {
    printf '%s\n' \
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"checklist","version":"1"}}}' \
        '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
        "$1" | "$siq" mcp --corpus "$repo/corpus"
}
row "mcp handshake" mcp '{"jsonrpc":"2.0","id":2,"method":"tools/list"}'
want '"serverInfo"' "mcp handshake"
want '"name":"check"' "mcp tools"
row "corpus lookup" mcp '{"jsonrpc":"2.0","id":2,"method":"resources/list"}'
want '.sq"' "corpus lookup"
row "api lookup" "$siq" api std.fs
want "read_text" "api lookup"
row "topic lookup" "$siq" topic packages
want "siq.lock" "topic lookup"

# A dependency added and locked, from a registry that is a directory.
cd "$work" || exit 2
row "library package" "$siq" new tidy
printf 'pub fn double(x: Int) -> Int {\n    x * 2\n}\n' >tidy/src/lib.sq
rm -f tidy/src/main.sq
cd tidy || exit 1
row "publish" "$siq" pkg publish --registry "$work/reg"
cd "$work/app" || exit 1
row "dependency added" "$siq" add tidy --registry "$work/reg"
row "dependency locked" "$siq" lock
row "lock holds it" grep -q "tidy" siq.lock
printf 'use tidy\n\nfn main() {\n    print(tidy.double(21))\n}\n' >src/main.sq
row "dependency used" "$siq" run
want "42" "dependency used"

row "release recorded" "$siq" lock --release
row "semver" "$siq" semver

echo "open: R.5   \`siq doc\`"
echo "open: 9.132 a registry over HTTP, signatures (a directory registry works, above)"
echo "not planned: browser tour"
echo "deferred: Python or JavaScript interop"
exit $failed
