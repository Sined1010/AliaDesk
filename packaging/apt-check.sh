#!/bin/sh
# apt-check.sh SOURCES DIR VERSION: does apt accept the package source in DIR with the key in SOURCES?
# Uses its own apt folders, not the package lists of the system.
set -eu
export LC_ALL=C
dir=$(realpath "$2")
version=$3
root=$(mktemp -d)
mkdir -p "$root/etc/sources.list.d" "$root/etc/preferences.d" "$root/state/lists/partial" \
    "$root/cache/archives/partial" "$root/dl"
: > "$root/status"
sed "s|^URIs: .*|URIs: file:$dir/|" "$1" > "$root/etc/sources.list.d/aliadesk.sources"
set -- -qq -o Dir::Etc="$root/etc" -o Dir::State="$root/state" -o Dir::State::status="$root/status" \
    -o Dir::Cache="$root/cache" -o APT::Sandbox::User= -o APT::Update::Error-Mode=any
apt-get "$@" update
cd "$root/dl"
apt-get "$@" download "aliadesk=$version"
test -n "$(ls)"
