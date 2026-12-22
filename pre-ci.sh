#!/bin/bash

# Pre-CI tests to run locally before pushing to GitHub.
# GitHub Actions runs this same script (.github/workflows/rust.yml).

set -ex

cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo tarpaulin --workspace
RUSTFLAGS="-D warnings" cargo test --workspace
#RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items

# Each feature on its own. CI runs these as a separate matrix job.
if [ -z "$PRE_CI_SKIP_FEATURES" ]; then
    for features in "" hw comb seq sv synth; do
        ci/check-features.sh "$features"
    done
fi
