#!/bin/bash
# build-signoff.sh <magic|netgen> <commit> <sha256>: build one tool into
# /opt/signoff. Used by flow/Containerfile.

set -euo pipefail
tool="$1" commit="$2" sha256="$3"
cd "$(mktemp -d)"
curl --fail --location --silent --show-error --retry 3 --output source.tar.gz \
    "https://github.com/RTimothyEdwards/$tool/archive/$commit.tar.gz"
echo "$sha256  source.tar.gz" | sha256sum --check
tar -xzf source.tar.gz --strip-components=1
# Netgen is not valid C23, the default of GCC since version 15. Magic sets the
# standard itself.
if [ "$tool" = netgen ]; then
    export CFLAGS="-g -O2 -std=gnu17"
fi
./configure --prefix=/opt/signoff
# The build of Magic has missing dependencies between its parts, so a parallel
# one can fail.
make
make install
