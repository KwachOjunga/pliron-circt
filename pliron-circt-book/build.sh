#!/usr/bin/env bash
# Builds the book into pliron-circt-book/book.
#
# Uses a pinned mdBook, downloaded once (5 MB) and checked against its
# checksum. Nothing is installed on the system. Linux on x86_64 only; set
# MDBOOK to use another mdBook.
set -euo pipefail
cd "$(dirname "$0")"

version=0.5.4
sha256=5222beabd3e37dc5be0d18ff99b79058469354db5c220153a1b92db5ba12be89
name=mdbook-v$version-x86_64-unknown-linux-musl.tar.gz
url=https://github.com/rust-lang/mdBook/releases/download/v$version/$name

if [ -z "${MDBOOK:-}" ]; then
    dir=${PLIRON_CIRCT_TOOLS:-$HOME/.cache/pliron-circt}/mdbook-$version
    MDBOOK=$dir/mdbook
    if [ ! -x "$MDBOOK" ]; then
        if [ "$(uname -sm)" != "Linux x86_64" ]; then
            echo "build.sh: no pinned mdBook for $(uname -sm). Install mdBook, and set MDBOOK to its path." >&2
            exit 1
        fi
        mkdir -p "$dir"
        tmp=$(mktemp -d)
        trap 'rm -rf "$tmp"' EXIT
        curl -sSL --fail --retry 3 -o "$tmp/$name" "$url"
        echo "$sha256  $tmp/$name" | sha256sum -c --quiet
        tar -xzf "$tmp/$name" -C "$tmp" mdbook
        mv "$tmp/mdbook" "$MDBOOK"
    fi
fi

"$MDBOOK" build
./check.py
