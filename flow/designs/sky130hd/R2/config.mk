# R2, see common.mk.
HERE := $(dir $(realpath $(lastword $(MAKEFILE_LIST))))

export DESIGN_NAME = alu

include $(HERE)common.mk
