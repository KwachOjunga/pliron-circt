# R5, see common.mk.
HERE := $(dir $(realpath $(lastword $(MAKEFILE_LIST))))

export DESIGN_NAME = rv32_exec

# The repair works with estimated wires. The real ones of this design cost 0.4 ns more, so
# it has to go on until 1 ns is left, and until each slope is 20% below its limit.
export SETUP_SLACK_MARGIN = 1.0
export SLEW_MARGIN        = 20

include $(HERE)common.mk
