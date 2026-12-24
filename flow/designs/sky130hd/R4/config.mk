# R4, see common.mk.
HERE := $(dir $(realpath $(lastword $(MAKEFILE_LIST))))

export DESIGN_NAME = uart

include $(HERE)common.mk
