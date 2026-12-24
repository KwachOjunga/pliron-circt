#!/bin/bash
# gds.sh <R1..R5>: take a reference design from Verilog to out/<design>, through every
# gate (make -C designs/R1 gds). The files get there only if everything passes.
#
# Needs Rust, a C++ compiler, Verilator, and docker or podman. It downloads the pinned
# tools and the physical-design image if they are not here.

set -euo pipefail
design="${1:?a design, such as R1}"
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
# `make` passes its options down, and the tests run `make` too.
unset MAKEFLAGS MFLAGS MAKELEVEL

if ! command -v verilator > /dev/null; then
    echo "error: gate G1 needs Verilator" >&2
    exit 1
fi
rm -rf "out/$design"
flow/fetch-tools.sh
if [ -z "${FLOW_RUN:-}" ] && ! flow/image.sh exists; then
    flow/image.sh pull
fi

export G1_REQUIRE_VERILATOR=1 REQUIRE_TOOLS=1 REQUIRE_FLOW=1 GDS_OUT="$root/out"
r="${design,,}"
names=("g1_$r" "g2_$r" "$r" "g3_$r" "sdc_$r" "layout_$r")
log="target/gds-$design.log"
mkdir -p target
cargo test -p irsim --test g1 --test g2 --test map --test g3 --test sdc --test layout \
    -- --include-ignored --exact "${names[@]}" 2>&1 | tee "$log"
# A name that matches no test is not an error for cargo.
for name in "${names[@]}"; do
    if ! grep -q "^test $name \.\.\. ok" "$log"; then
        echo "error: the test $name did not run" >&2
        rm -rf "out/$design"
        exit 1
    fi
done
grep '^test .* \.\.\. ok' "$log" > "out/$design/reports/tests.txt"
echo "everything passed: see out/$design"
