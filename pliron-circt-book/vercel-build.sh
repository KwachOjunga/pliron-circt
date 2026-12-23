#!/usr/bin/env bash
# Builds the book on Vercel's build machine. vercel.json calls it.
#
# The machine runs Amazon Linux 2023, and starts empty for each build. This
# adds the few programs that build.sh needs, if any is missing, and then does
# the same build as everywhere else. A broken link stops the deployment.
set -euo pipefail
cd "$(dirname "$0")"

# The book includes a file from outside this folder.
if [ ! -f ../v-parser/examples/counter/counter.sv ]; then
    echo "vercel-build.sh: the rest of the repository is missing. In the project's settings on Vercel," >&2
    echo "turn on 'Include files outside the root directory in the Build Step'." >&2
    exit 1
fi

missing=()
for tool in curl tar gzip python3; do
    command -v "$tool" >/dev/null || missing+=("$tool")
done
if [ ${#missing[@]} -gt 0 ]; then
    echo "Installing ${missing[*]}"
    dnf install -y -q "${missing[@]}"
fi

./build.sh
