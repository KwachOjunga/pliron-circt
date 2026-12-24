#!/bin/bash
# Download the circuits pinned in flow/benchmarks.lock (make benchmarks) to
# $TOOLS_DIR/benchmarks/<suite>/<name>.aig. Needs curl and sha256sum.
#
# A file that is there with the right checksum is not downloaded again.

set -euo pipefail
source "$(dirname "$0")/tools.sh"

staging="$(mktemp -d)"
trap 'rm -rf "$staging"' EXIT
circuits=0
while read -r sum suite url; do
    case "$sum" in '' | \#*) continue ;; esac
    file="$TOOLS_DIR/benchmarks/$suite/${url##*/}"
    circuits=$((circuits + 1))
    if echo "$sum  $file" | sha256sum --check --status 2> /dev/null; then
        continue
    fi
    echo "downloading $url"
    new="$staging/${url##*/}"
    curl --fail --location --silent --show-error --retry 3 --output "$new" "$url"
    if ! echo "$sum  $new" | sha256sum --check --status; then
        echo "error: $url does not have the checksum in flow/benchmarks.lock" >&2
        exit 1
    fi
    mkdir -p "${file%/*}"
    mv "$new" "$file"
done < "$FLOW_DIR/benchmarks.lock"
echo "$circuits benchmarks are in $TOOLS_DIR/benchmarks"
