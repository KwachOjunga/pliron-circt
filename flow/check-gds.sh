#!/bin/bash
# check-gds.sh <R1..R5>: check out/<design> again (make -C designs/R1 check-gds): the
# checksums, and both proofs with ABC. It needs only `make tools`.

set -euo pipefail
design="${1:?a design, such as R1}"
source "$(dirname "$0")/tools.sh"
cd "$FLOW_DIR/../out/$design"
sha256sum --check --quiet SHA256SUMS
echo "the files have their checksums"
for name in netlist layout; do
    if ! "$ABC" -c "cec proof/$name-source.aig proof/$name.aig" | grep "Networks are equivalent"; then
        echo "error: the $name is not equal to the source" >&2
        exit 1
    fi
done
