#!/bin/sh
# Install only the native CLI from a local checkout.
set -eu
cd "$(dirname "$0")"
bin=${CLIMIT_BIN_DIR:-"$HOME/.local/bin"}
case "$bin" in /*) ;; *) echo "Use an absolute CLIMIT_BIN_DIR" >&2; exit 1 ;; esac
dest="$bin/climit"
mkdir -p "$bin"
if [ -L "$dest" ] || [ -e "$dest" ]; then
  echo "Keeping $dest. See docs/migration.md for upgrades." >&2
  exit 1
fi
target_dir=${CARGO_TARGET_DIR:-target}
host=$(rustc -vV | sed -n 's/^host: //p')
test -n "$host"
cargo build --locked --release --bin climit --target-dir "$target_dir" --target "$host"
tmp=$(mktemp "$bin/.climit.XXXXXX")
trap 'rm -f "$tmp"' EXIT
cp "$target_dir/$host/release/climit" "$tmp"
chmod 755 "$tmp"
ln "$tmp" "$dest"
echo "Installed $dest. Run it with help to see optional integrations."
