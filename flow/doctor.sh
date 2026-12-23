#!/bin/bash
# Check the tools of the physical-design image (make flow-doctor). It runs
# inside the image.
#
# As in verify-tools.sh, a checker must also reject something that is wrong,
# since gate G4 will rely on it.

set -euo pipefail
source "$(dirname "$0")/tools.sh"
source "$FLOW_DIR/checks.sh"
cd "$work"

pdk="$PDK_ROOT/$PDK"
hd="$pdk/libs.ref/sky130_fd_sc_hd"
platform="$FLOW_HOME/platforms/sky130hd"

for f in "$platform"/{config.mk,drc/sky130hd_drc.py,lvs/sky130hd_lvs.py,gds/sky130_fd_sc_hd.gds} \
    "$pdk"/libs.tech/{magic/sky130A.magicrc,netgen/sky130A_setup.tcl} \
    "$hd"/{gds/sky130_fd_sc_hd.gds,lef/sky130_fd_sc_hd.lef,spice/sky130_fd_sc_hd.spice}; do
    check "file $f" test -s "$f"
done

expect "openroad $OPENROAD_VERSION" "$OPENROAD_VERSION" openroad -version
expect "klayout $KLAYOUT_VERSION" "=$KLAYOUT_VERSION=" \
    python3 -c 'import klayout.db as db; print(f"={db.__version__}=")'
expect "magic $MAGIC_VERSION" "$MAGIC_VERSION" magic --version
expect "netgen $NETGEN_VERSION" "Netgen $NETGEN_VERSION " netgen -batch quit

# OpenSTA is part of OpenROAD: the image has no program `sta`.
cat > top.v << 'V'
module top(input clk, input d, output q);
  wire n;
  sky130_fd_sc_hd__dfxtp_1 a (.CLK(clk), .D(d), .Q(n));
  sky130_fd_sc_hd__dfxtp_1 b (.CLK(clk), .D(n), .Q(q));
endmodule
V
for corner in tt_025C_1v80 ss_100C_1v60 ff_n40C_1v95; do
    for period in 10 0.1; do
        cat > "sta-$period.tcl" << TCL
read_lef $hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef $hd/lef/sky130_fd_sc_hd.lef
read_liberty $hd/lib/sky130_fd_sc_hd__$corner.lib
read_verilog top.v
link_design top
create_clock -name clk -period $period [get_ports clk]
report_checks
TCL
    done
    expect "timing is met at 10 ns, $corner" "slack (MET)" openroad -exit sta-10.tcl
    expect "timing is violated at 0.1 ns, $corner" "slack (VIOLATED)" openroad -exit sta-0.1.tcl
done

# A wire of metal 1 must be at least 0.14 um wide.
for width in 0.14 0.10; do
    cat > "drc-$width.tcl" << TCL
box 0um 0um 5um ${width}um
paint metal1
select top cell
drc style drc(full)
drc check
drc catchup
puts "errors: [drc list count total]."
quit -noprompt
TCL
    cat > "drc-$width.py" << PY
import klayout.db as db
layout = db.Layout()
layout.dbu = 0.001
cell = layout.create_cell("wire")
cell.shapes(layout.layer(68, 20)).insert(db.DBox(0, 0, 5, $width))
layout.write("drc-$width.gds")
PY
    # The deck that ORFS uses, called and counted as its Makefile does.
    cat > "drc-$width.sh" << SH
python3 drc-$width.py
python3 $FLOW_HOME/util/klayout_drc.py --deck=$platform/drc/sky130hd_drc.py \\
    --in-gds=drc-$width.gds --report-file=drc-$width.lyrdb
echo "errors: \$(grep -c '<value>' drc-$width.lyrdb)."
SH
done
magic=(magic -dnull -noconsole -rcfile "$pdk/libs.tech/magic/sky130A.magicrc")
expect "magic accepts a wire that is wide enough" "errors: 0." "${magic[@]}" drc-0.14.tcl
expect "magic rejects a wire that is too thin" "errors: 1." "${magic[@]}" drc-0.10.tcl
expect "klayout accepts a wire that is wide enough" "errors: 0." bash drc-0.14.sh
expect "klayout rejects a wire that is too thin" "errors: 1." bash drc-0.10.sh

# A cell against itself, and against one with a pull-up that goes to ground.
sed -n '/^\.subckt sky130_fd_sc_hd__nand2_1 /I,/^\.ends/Ip' \
    "$hd/spice/sky130_fd_sc_hd.spice" > gold.spice
cp gold.spice good.spice
sed '/^X0 /s/ VPWR / VGND /' gold.spice > bad.spice
check "the wrong cell differs" bash -c '! cmp gold.spice bad.spice'
for v in good bad; do
    cat > "lvs-$v.tcl" << TCL
lvs {gold.spice sky130_fd_sc_hd__nand2_1} {$v.spice sky130_fd_sc_hd__nand2_1} \\
    $pdk/libs.tech/netgen/sky130A_setup.tcl $v.out
quit
TCL
done
expect "netgen matches equal circuits" "Circuits match uniquely." netgen -batch source lvs-good.tcl
expect "netgen rejects a wrong circuit" "do not match" netgen -batch source lvs-bad.tcl

finish
