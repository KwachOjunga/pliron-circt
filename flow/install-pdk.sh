#!/bin/bash
# install-pdk.sh <url> <directory> "<package> <sha256>"...: unpack the sky130A
# part of packages of the PDK. Used by flow/Containerfile.

set -euo pipefail
url="$1" to="$2"
shift 2
mkdir -p "$to"
for package in "$@"; do
    read -r name sha256 <<< "$package"
    echo "unpacking $name"
    curl --fail --location --silent --show-error --retry 3 \
        --output package.tar.zst "$url/$name.tar.zst"
    echo "$sha256  package.tar.zst" | sha256sum --check
    zstd --decompress --stdout package.tar.zst | tar -x -C "$to" --wildcards 'sky130A/*'
    rm package.tar.zst
done
