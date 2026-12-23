#!/usr/bin/env bash
# Writes the listings in src/listings again, from the real compiler.
# Run it after a change to the importer, the lowerings or the printers.
# Needs `make tools` (for ABC and the sky130 cells).
set -euo pipefail
cd "$(dirname "$0")/.."
out=pliron-circt-book/src/listings
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# shellcheck source=/dev/null
source flow/tools.sh

counter=v-parser/examples/counter/counter.sv
stages() { cargo run -q -p irsim --example stages -- "$@"; }
importer() { cargo run -q -p v-parser -- --format compact "$@"; }

mkdir -p "$out"
stages "$counter" "$work"
cp "$work"/*.txt "$out"
stages --sizes "$out/sizes.md" designs/R{1,2,3,4,5}

# ABC chooses sky130 cells for the counter's logic.
lib="$SKY130_HD/lib/sky130_fd_sc_hd__tt_025C_1v80.lib"
"$ABC" -c "read_lib $lib; read_aiger $work/counter.aig; strash; dch; map; print_gates" >"$work/abc"
{
    printf '| Cell | How many | Area, µm² | Output |\n|---|---:|---:|---|\n'
    sed -nE 's/^(sky130_\w+) +Fanin = +[0-9]+ +Instance = +([0-9]+) +Area = +([0-9.]+).*% +[0-9]+ +[0-9]+ +(.*)$/\1\t\2\t\3\t\4/p' "$work/abc" |
        sed -E 's/\|/\\|/g; s/^(.*)\t(.*)\t(.*)\t(.*)$/| `\1` | \2 | \3 | \4 |/'
    sed -nE 's/^TOTAL +Instance = +([0-9]+) +Area = +([0-9.]+).*/| **Total** | **\1** | **\2** | |/p' "$work/abc"
} >"$out/cells.md"

importer designs/R5/rtl/rv32_alu.sv >"$out/rv32-alu.txt"
importer designs/R5/rtl/rv32_alu.sv designs/R5/rtl/rv32_exec.sv >"$work/exec"
# The top module's named wires: without the numbered lines and the register file.
awk '/^module/ && n++ { exit } !/^  (%|regs\[)/' "$work/exec" >"$out/rv32-exec.txt"

cp pliron-circt-book/examples/latch.sv "$work/latch.sv"
importer=$PWD/target/debug/v-parser
(cd "$work" && ! "$importer" latch.sv) >"$out/latch-error.txt" 2>&1
