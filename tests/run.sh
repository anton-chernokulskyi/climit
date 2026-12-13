#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export CLIMIT_BIN_DIR="$work/bin with spaces"
"${TEST_SHELL:-sh}" install.sh
cli="$CLIMIT_BIN_DIR/climit"
test "$("$cli" version)" = "climit $(cat VERSION)"
if "${TEST_SHELL:-sh}" install.sh; then exit 1; fi
rm "$cli"
ln -s "$work/missing" "$cli"
if "${TEST_SHELL:-sh}" install.sh; then exit 1; fi
test -L "$cli"
test ! -e "$work/missing"
