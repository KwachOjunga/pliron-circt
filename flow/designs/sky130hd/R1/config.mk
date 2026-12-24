# R1 for OpenROAD-flow-scripts. tools/irsim/tests/layout.rs copies this file next to
# the netlist and the constraints that we write, and runs the flow there.
HERE := $(dir $(realpath $(lastword $(MAKEFILE_LIST))))

export DESIGN_NAME = counter
export PLATFORM    = sky130hd

# With this set, the synthesis step only copies the netlist.
export SYNTH_NETLIST_FILES = $(HERE)counter.v
export VERILOG_FILES       = $(SYNTH_NETLIST_FILES)
export SDC_FILE            = $(HERE)counter.sdc

# 40 cells would fit in 20 um, but the power straps of the platform are 27 um
# apart. The core has to hold some of each net, and starts on a row and a site.
export DIE_AREA  = 0 0 80 80
export CORE_AREA = 5.52 5.44 74.52 73.44
