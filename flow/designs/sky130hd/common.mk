# The settings that the designs share, for OpenROAD-flow-scripts. A config.mk sets
# DESIGN_NAME and HERE, the directory with the netlist and the constraints that we
# write, and then includes this file. tools/irsim/tests/layout.rs puts them together.

export PLATFORM = sky130hd

# With this set, the synthesis step only copies the netlist.
export SYNTH_NETLIST_FILES = $(HERE)$(DESIGN_NAME).v
export VERILOG_FILES       = $(SYNTH_NETLIST_FILES)
export SDC_FILE            = $(HERE)$(DESIGN_NAME).sdc

# Place and route has to meet the timing at each of these corners at once. The first
# one also gives the power.
LIB := $(PDK_ROOT)/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd
export CORNERS           = typical slow fast
export TYPICAL_LIB_FILES = $(LIB)__tt_025C_1v80.lib
export SLOW_LIB_FILES    = $(LIB)__ss_100C_1v60.lib
export FAST_LIB_FILES    = $(LIB)__ff_n40C_1v95.lib

# Cells with a DRC error of their own. See flow/sky130_fd_sc_hd.dont_use.
export DONT_USE_CELLS += sky130_fd_sc_hd__a2111oi_0 sky130_fd_sc_hd__buf_16 \
    sky130_fd_sc_hd__clkdlybuf4s15_1 sky130_fd_sc_hd__clkdlybuf4s18_1

# Diodes for long wires, with a margin.
export POST_DETAIL_ROUTE_TCL = $(HERE)antennas.tcl

# A square whose cells fill 45% of the rows, before the buffers and the clock tree. A
# design with a DIE_AREA of its own does not use this.
ifndef DIE_AREA
export CORE_UTILIZATION  = 45
export CORE_ASPECT_RATIO = 1
endif

# The power grid is that of the platform: rails on met1, and straps on met4 and met5,
# 27 um apart. The pins go where the wires are shortest, on met2 and met3.
