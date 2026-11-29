#!/bin/bash
# Run cargo-mutants locally. See docs/testing.md.
#
# Usage: scripts/mutants.sh                 every file (slow: ~800 mutants)
#        scripts/mutants.sh <file>...        only the given files
#        scripts/mutants.sh --diff [base]    only code changed since <base>
#                                            (default: origin/main)
#
# Results go to mutants.out/ (git-ignored); mutants.out/missed.txt lists the
# changes no test noticed. Configuration: .cargo/mutants.toml.

set -euo pipefail
cd "$(dirname "$0")/.."

if [ "${1:-}" = --diff ]; then
    base="${2:-origin/main}"
    diff_file="$(mktemp)"
    trap 'rm -f "$diff_file"' EXIT
    git diff "$base"... > "$diff_file"
    cargo mutants --in-diff "$diff_file"
elif [ "$#" -gt 0 ]; then
    files=()
    for f in "$@"; do files+=(-f "$f"); done
    cargo mutants "${files[@]}"
else
    cargo mutants
fi
