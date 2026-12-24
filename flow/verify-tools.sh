#!/bin/bash
# Check that the pinned tools are there, have the pinned versions, and work
# (make verify-tools). It downloads nothing; `make tools` does.
#
# An equivalence checker that accepts everything would make gates G2 and G3
# worthless, so each one must also reject a circuit that is wrong.

set -euo pipefail
source "$(dirname "$0")/tools.sh"
source "$FLOW_DIR/checks.sh"

for f in "$YOSYS" "$ABC" "$EQY" "$SUITE_DIR"/bin/{iverilog,vvp} "$SKY130_HD"; do
    if [ ! -e "$f" ]; then
        echo "FAIL  $f is missing: run 'make tools'"
        exit 1
    fi
done

expect "yosys $YOSYS_VERSION" "Yosys $YOSYS_VERSION " "$YOSYS" -V
expect "eqy $EQY_VERSION" "EQY $EQY_VERSION" "$EQY" --version

# A simulation of the layout is worth nothing if the delays in its SDF are not used.
cat > "$work/delay.sdf" << 'S'
(DELAYFILE (SDFVERSION "3.0") (TIMESCALE 1ns)
 (CELL (CELLTYPE "sky130_fd_sc_hd__inv_1") (INSTANCE dut)
  (DELAY (ABSOLUTE (IOPATH A Y (3.0::3.0) (3.0::3.0))))))
S
cat > "$work/delay.v" << V
\`timescale 1ns/1ps
module bench;
  reg a = 0;
  wire y;
  sky130_fd_sc_hd__inv_1 dut(.A(a), .Y(y));
  initial begin
    \$sdf_annotate("$work/delay.sdf", bench);
    #10 a = 1;
    #2 \$write("after 2 ns %b, ", y);
    #2 \$display("after 4 ns %b", y);
  end
endmodule
V
check "iverilog reads the models of the cells" "$SUITE_DIR/bin/iverilog" -g2012 -gspecify -Tmax \
    -s bench -o "$work/delay.vvp" "$work/delay.v" \
    "$SKY130_HD/verilog/primitives.v" "$SKY130_HD/verilog/sky130_fd_sc_hd.v"
expect "iverilog uses the delays of SDF" "after 2 ns 1, after 4 ns 0" "$SUITE_DIR/bin/vvp" -n "$work/delay.vvp"

# One full adder written in three ways, the last of them wrong.
cat > "$work/gold.v" << 'V'
module top(input a, input b, input c, output s, output o);
  assign {o, s} = a + b + c;
endmodule
V
cat > "$work/good.v" << 'V'
module top(input a, input b, input c, output s, output o);
  assign s = a ^ b ^ c;
  assign o = (a & b) | (c & (a ^ b));
endmodule
V
sed 's/a & b/a | b/' "$work/good.v" > "$work/bad.v"

for v in gold good bad; do
    check "yosys writes $v.aig" "$YOSYS" -q -p \
        "read_verilog $work/$v.v; synth -flatten -top top; aigmap; write_aiger $work/$v.aig"
done
expect "abc proves equal circuits" "Networks are equivalent" \
    "$ABC" -c "cec $work/gold.aig $work/good.aig"
expect "abc rejects a wrong circuit" "Networks are NOT EQUIVALENT" \
    "$ABC" -c "cec $work/gold.aig $work/bad.aig"

for v in good bad; do
    cat > "$work/$v.eqy" << CONFIG
[gold]
read_verilog $work/gold.v
prep -top top
[gate]
read_verilog $work/$v.v
prep -top top
[strategy simple]
use sat
depth 2
CONFIG
done
expect "eqy proves equal circuits" "Successfully proved designs equivalent" \
    "$EQY" -f -d "$work/eqy-good" "$work/good.eqy"
expect "eqy rejects a wrong circuit" "Failed to prove equivalence" \
    "$EQY" -f -d "$work/eqy-bad" "$work/bad.eqy"

# Every cell of every corner has a Verilog model, and yosys can read both.
models="$SKY130_HD/verilog/sky130_fd_sc_hd.v"
for lib in "$SKY130_HD"/lib/*.lib; do
    name="$(basename "$lib" .lib)"
    sed -nE 's/^ *cell *\("?([A-Za-z0-9_]+)"?\).*/\1/p' "$lib" | sort -u > "$work/cells"
    sed -nE 's/^module +([A-Za-z0-9_]+).*/\1/p' "$models" | sort -u > "$work/modules"
    comm -23 "$work/cells" "$work/modules" > "$work/log"
    count="$(wc -l < "$work/cells")"
    if [ "$count" = "$SKY130_HD_CELLS" ] && [ ! -s "$work/log" ]; then
        pass "$name: $count cells, all with a Verilog model"
    else
        fail "$name: $count cells, expected $SKY130_HD_CELLS, each with a Verilog model"
    fi
    check "yosys reads $name" "$YOSYS" -q -p "read_liberty -lib $lib"
done

# Map the adder onto real cells, and prove the result with the cell functions.
lib="$SKY130_HD/lib/sky130_fd_sc_hd__tt_025C_1v80.lib"
check "yosys and abc map to sky130 cells" "$YOSYS" -q -p \
    "read_verilog $work/gold.v; synth -flatten -top top; abc -liberty $lib; opt_clean;
     select -assert-min 1 t:sky130_fd_sc_hd__*; write_verilog -noattr $work/mapped.v;
     design -reset; read_liberty -ignore_miss_func $lib; read_verilog $work/mapped.v;
     synth -flatten -top top; aigmap; write_aiger $work/mapped.aig"
expect "abc proves the mapped adder" "Networks are equivalent" \
    "$ABC" -c "cec $work/gold.aig $work/mapped.aig"

finish
