#!/bin/bash
# Run a cargo-fuzz target locally. See docs/testing.md.
#
# Usage: scripts/fuzz.sh <target> [seconds]     (default: 300 seconds)
#        scripts/fuzz.sh all [seconds]          (every target, one after another)
#
# Targets: parse_verify, eval_diff. Needs a nightly toolchain and cargo-fuzz.
# The growing corpus is kept in fuzz/corpus/<target> (git-ignored); the
# committed seeds in fuzz/seeds/<target> are read but never written.

set -euo pipefail
cd "$(dirname "$0")/.."

target="${1:?usage: scripts/fuzz.sh <target>|all [seconds]}"
seconds="${2:-300}"

run() {
    local t="$1"
    local args=(-max_total_time="$seconds")
    local dirs=("fuzz/corpus/$t")
    mkdir -p "fuzz/corpus/$t"
    [ -d "fuzz/seeds/$t" ] && dirs+=("fuzz/seeds/$t")
    [ -f "fuzz/dict/$t.dict" ] && args+=(-dict="fuzz/dict/$t.dict")
    [ "$t" = parse_verify ] && args+=(-max_len=4096)
    cargo +nightly fuzz run "$t" "${dirs[@]}" -- "${args[@]}"
}

if [ "$target" = all ]; then
    for t in parse_verify eval_diff; do run "$t"; done
else
    run "$target"
fi
