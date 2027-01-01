#!/bin/sh
# Turns a folder with .deb files into a signed package source. Signs with the only key in GNUPGHOME.
set -eu
cd "$1"
apt-ftparchive packages . > Packages
# a "./" in Filename would end up in the GitHub address
sed -i 's|^Filename: \./|Filename: |' Packages
gzip -9nkf Packages
release=$(apt-ftparchive \
    -o APT::FTPArchive::Release::Origin=AliaDesk \
    -o APT::FTPArchive::Release::Label=AliaDesk \
    -o APT::FTPArchive::Release::Suite=stable \
    -o APT::FTPArchive::Release::Architectures=amd64 \
    release .)
printf '%s\n' "$release" | gpg --batch --yes --clearsign -o InRelease
