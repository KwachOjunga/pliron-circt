#!/bin/bash
# Lint and test the crate with only the given features enabled.
#
# Usage: ci/check-features.sh <features>   e.g. "hw", "comb", or "" for none.
# Each dialect must build on its own with only the features it declares in
# Cargo.toml (audit finding M11).

set -ex

features="$1"
args=(--no-default-features)
if [ -n "$features" ]; then
    args+=(--features "$features")
fi

cargo clippy "${args[@]}" --all-targets -- -D warnings
RUSTFLAGS="-D warnings" cargo test "${args[@]}"
