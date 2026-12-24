# R3, see common.mk.
HERE := $(dir $(realpath $(lastword $(MAKEFILE_LIST))))

export DESIGN_NAME = fifo

include $(HERE)common.mk
