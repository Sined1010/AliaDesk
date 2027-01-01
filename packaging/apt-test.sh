#!/bin/sh
# Signs a probe package with a throwaway key. apt must take it and refuse every broken variant.
# Installs nothing, leaves small folders in the temp directory.
set -eu
here=$(dirname "$(realpath "$0")")
work=$(mktemp -d)

mkdir -p "$work/pkg/DEBIAN"
cat > "$work/pkg/DEBIAN/control" <<EOF
Package: aliadesk
Version: 0.0.1-1
Architecture: amd64
Maintainer: AliaDesk test <test@example.org>
Description: probe
EOF

sed '/^Signed-By:/q' "$here/aliadesk.sources" > "$work/none.sources"
for key in wrong good; do
    export GNUPGHOME="$work/$key"
    mkdir -m 700 "$GNUPGHOME"
    gpg --batch --quiet --passphrase '' --quick-generate-key 'AliaDesk test' ed25519 sign never
    { cat "$work/none.sources"; gpg --armor --export | sed 's/^$/./; s/^/ /'; } > "$work/$key.sources"
done
# from here on GNUPGHOME is the good key
trap 'for key in wrong good; do GNUPGHOME="$work/$key" gpgconf --kill gpg-agent || true; done' EXIT

fresh() {
    repo=$(mktemp -d)
    dpkg-deb --root-owner-group -b "$work/pkg" "$repo/aliadesk_0.0.1-1_amd64.deb" > /dev/null
    "$here/apt-sign.sh" "$repo"
    # file: accepts "./", the GitHub address does not
    grep -q '^Filename: aliadesk_' "$repo/Packages"
}
check() { "$here/apt-check.sh" "$work/$1.sources" "$repo" "$2" > "$work/log" 2>&1; }
refused() {
    if check "$2" "$3"; then
        echo "apt accepted: $1" >&2
        exit 1
    fi
    echo "refused: $1"
}

fresh
check good 0.0.1-1 || { cat "$work/log" >&2; exit 1; }
echo "accepted: signed package"
refused "other version" good 0.0.2-1
refused "wrong key" wrong 0.0.1-1
refused "no key" none 0.0.1-1

printf x >> "$repo/aliadesk_0.0.1-1_amd64.deb"
refused "changed package" good 0.0.1-1

fresh
sed -i 's/probe/prObe/' "$repo/Packages"
gzip -9nkf "$repo/Packages"
refused "changed list" good 0.0.1-1

fresh
mv "$repo/InRelease" "$repo/unused"
refused "unsigned list" good 0.0.1-1
