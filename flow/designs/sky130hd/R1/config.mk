# R1, see common.mk.
HERE := $(dir $(realpath $(lastword $(MAKEFILE_LIST))))

export DESIGN_NAME = counter

# 40 cells would fit in 20 um, but the power straps of the platform are 27 um
# apart. The core has to hold some of each net, and starts on a row and a site.
export DIE_AREA  = 0 0 80 80
export CORE_AREA = 5.52 5.44 74.52 73.44

include $(HERE)common.mk
