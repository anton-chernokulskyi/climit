#!/bin/sh
# Install a verified stable release. A separate install.sh builds a local checkout.
set -eu
fail() { printf '%s\n' "$*" >&2; exit 1; }
digest() { openssl dgst -sha256 -binary < "$1" | od -An -tx1 | tr -d ' \n'; }
fetch() { curl -fsSL --proto '=https' --proto-redir '=https' --max-time 120 "$1" -o "$2"; }
install_climit() {
    [ "$#" -le 1 ] || fail 'Usage: install-cli.sh [--upgrade|--uninstall]'
    mode=${1:-install}
    case "$mode" in install|--upgrade|--uninstall) ;; *) fail "Unknown option: $mode";; esac
    bin=${CLIMIT_BIN_DIR:-"$HOME/.local/bin"}
    case "$bin" in /*) ;; *) fail 'Choose an absolute CLIMIT_BIN_DIR';; esac
    for tool in openssl awk tar curl od; do command -v "$tool" >/dev/null || fail "Missing $tool"; done
    mkdir -p "$bin"
    dest="$bin/climit"
    receipt="$bin/.climit-receipt"
    lock="$bin/.climit-install-lock"
    mkdir "$lock" || fail "Installation already in progress: $lock"
    trap 'rm -rf "$lock"' EXIT
    trap 'exit 1' HUP INT TERM
    for path in "$dest" "$receipt"; do
        [ ! -L "$path" ] || fail "Keeping symlink $path"
    done
    if [ "$mode" = install ]; then
        [ ! -e "$dest" ] && [ ! -e "$receipt" ] || fail 'Already present. Use --upgrade for a managed installation.'
    else
        [ -f "$dest" ] && [ -f "$receipt" ] || fail 'No managed installation'
        read -r old installed < "$receipt"
        [ "${#old}" -eq 64 ] && [ "$(digest "$dest")" = "$old" ] || fail 'Keeping modified executable'
        if [ "$mode" = --uninstall ]; then
            rm "$dest" "$receipt"
            echo 'Removed the CLI. Local settings and handoffs are preserved.'
            return
        fi
    fi
    case "$(uname -s)" in Darwin) os=darwin;; Linux) os=linux;; *) fail 'Unsupported OS';; esac
    case "$(uname -m)" in arm64|aarch64) arch=arm64;; x86_64|amd64) arch=x64;; *) fail 'Unsupported CPU';; esac
    base=https://github.com/anton-chernokulskyi/climit/releases
    cat > "$lock/public.pem" <<'KEY'
-----BEGIN PUBLIC KEY-----
MIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEAv0k/aGIhu9cNKl36frh/
fFO1Rv9uESRLndpSbJnmtEYHLngCLsYSgp2hKurbDrmdROmCvkiongFNMvGmMCT6
3FERkThMHMTHL90/RIwbp+wsM8IUIvXByuaSqrO1hypktcZ5IGSU6efyGDJUMjAL
ZrWJXe3OgAC+g8ylNxWMAc2+SiNefinIkOUCYc1YgVQUpR6MyGMOeRqBIrJv4Tzi
iToxDQFQipf7L0NO7oET9EMK6H9x8aaj35X+WYEqkik1oozjpTcSUSJetR2wmxsx
gB3oKw5SZV0DdZ4zG27iC+LO3H7e4R1eyO9GA22ALhJLsav16lMTMHC2oEAtPCA/
24dw1ot5lSV5e8rLq/uzwgzjtGpBRaJXqtjzhebJ51REP3aV2W56V0cJz4mtu019
z5rlB9j/XcAjz34V3n1jdsPa4q9JRf4WpEXZRr5m2UdA66qX1CFg7Hl2N80eJvGO
6SpY2g1LEfUdM4YBglhpHbEMbyG0iMWyI67uDtth5y9BAgMBAAE=
-----END PUBLIC KEY-----
KEY
    fetch "$base/latest/download/SHA256SUMS" "$lock/sums"
    fetch "$base/latest/download/SHA256SUMS.sig" "$lock/signature"
    openssl dgst -sha256 -verify "$lock/public.pem" -signature "$lock/signature" "$lock/sums" >/dev/null || fail 'Invalid release signature'
    suffix="-$os-$arch.tar.gz"
    asset=$(awk -v suffix="$suffix" '$2 ~ /^climit-[0-9]+\.[0-9]+\.[0-9]+-/ && substr($2,length($2)-length(suffix)+1)==suffix { print $2 }' "$lock/sums")
    version=${asset#climit-}
    version=${version%"$suffix"}
    printf '%s\n' "$version" | awk 'NR!=1 || !/^[0-9]+\.[0-9]+\.[0-9]+$/ {exit 1}' || fail 'Missing or ambiguous release'
    if [ "$mode" = --upgrade ]; then
        awk -v a="$version" -v b="$installed" 'BEGIN{split(a,x,"[.]");split(b,y,"[.]");for(i=1;i<=3;i++)if(x[i]+0!=y[i]+0)exit (x[i]+0<y[i]+0)}' || fail 'Refusing a downgrade'
    fi
    fetch "$base/download/v$version/$asset" "$lock/cli.tar.gz"
    expected=$(awk -v name="$asset" '$2==name {print $1}' "$lock/sums")
    [ "${#expected}" -eq 64 ] && [ "$(digest "$lock/cli.tar.gz")" = "$expected" ] || fail 'Invalid archive checksum'
    tar -xOzf "$lock/cli.tar.gz" climit > "$lock/new"
    chmod 755 "$lock/new"
    [ "$("$lock/new" version)" = "climit $version" ] || fail 'Unexpected CLI version'
    printf '%s %s\n' "$(digest "$lock/new")" "$version" > "$lock/receipt"
    if [ "$mode" = install ]; then
        ln "$lock/new" "$dest"
    else
        [ ! -L "$dest" ] && [ "$(digest "$dest")" = "$old" ] || fail 'Installation changed'
        mv -f "$lock/new" "$dest"
    fi
    mv -f "$lock/receipt" "$receipt"
    echo "Installed Climit $version at $dest"
}
install_climit "$@"
