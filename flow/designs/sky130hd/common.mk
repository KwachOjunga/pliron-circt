# The settings that the designs share, for OpenROAD-flow-scripts. A config.mk sets
# DESIGN_NAME and HERE, the directory with the netlist and the constraints that we
# write, and then includes this file. tools/irsim/tests/layout.rs puts them together.

export PLATFORM = sky130hd

# With this set, the synthesis step only copies the netlist.
export SYNTH_NETLIST_FILES = $(HERE)$(DESIGN_NAME).v
export VERILOG_FILES       = $(SYNTH_NETLIST_FILES)
export SDC_FILE            = $(HERE)$(DESIGN_NAME).sdc

# A square whose cells fill 45% of the rows, before the buffers and the clock tree. A
# design with a DIE_AREA of its own does not use this.
ifndef DIE_AREA
export CORE_UTILIZATION  = 45
export CORE_ASPECT_RATIO = 1
endif

# The power grid is that of the platform: rails on met1, and straps on met4 and met5,
# 27 um apart. The pins go where the wires are shortest, on met2 and met3.
