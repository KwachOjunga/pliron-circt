# Reference design corpus R1–R5. See README.md.
#
#   make sim          build and run every testbench in Verilator
#   make lint         lint every design's RTL on its own (verilator -Wall)
#   make sim-R3       one design (also lint-R3)
#   make sim SEED=7   another random seed (default 1)
#   make sim CYCLES=n run for n cycles instead of each testbench's default
#   make trace-R3 CYCLES=n TRACE=path
#                     one design, without lint, with the trace written to path
#                     (gate G1, tools/irsim)
#   make clean

DESIGNS := R1 R2 R3 R4 R5
SEED ?= 1
CYCLES ?=
VERILATOR ?= verilator
BUILD := build
# How many compilers may run at once. 0: one for each CPU.
JOBS ?= 0
VFLAGS := --timing --timescale 1ns/1ps -Wall -j $(JOBS)
# The RTL must be clean under -Wall (see `lint`). Testbench-only style
# warnings vary between Verilator versions, so they are reported but do not
# fail the simulation build.
TB_VFLAGS := $(VFLAGS) -Wno-fatal

# The top module of a design, read from its config.toml.
top = $(shell sed -n 's/^top *= *"\(.*\)"/\1/p' $(1)/config.toml)

.PHONY: sim lint clean $(addprefix sim-,$(DESIGNS)) $(addprefix trace-,$(DESIGNS)) $(addprefix lint-,$(DESIGNS))

sim: $(addprefix sim-,$(DESIGNS))
lint: $(addprefix lint-,$(DESIGNS))

PLUSARGS = +seed=$(SEED) $(if $(CYCLES),+cycles=$(CYCLES))

$(addprefix sim-,$(DESIGNS)): sim-%: lint-% $(BUILD)/%/obj/sim
	$(BUILD)/$*/obj/sim $(PLUSARGS) +trace=$(BUILD)/$*/trace.txt

$(addprefix trace-,$(DESIGNS)): trace-%: $(BUILD)/%/obj/sim
	@test -n "$(TRACE)" || { echo "set TRACE=<path>"; exit 1; }
	$(BUILD)/$*/obj/sim $(PLUSARGS) +trace=$(TRACE)

$(addprefix lint-,$(DESIGNS)): lint-%:
	$(VERILATOR) --lint-only -Wall --top-module $(call top,$*) $(wildcard $*/rtl/*.sv)

clean:
	rm -rf $(BUILD)

# Verilator leaves an up-to-date binary alone, so touch it for make.
.SECONDEXPANSION:
$(patsubst %,$(BUILD)/%/obj/sim,$(DESIGNS)): $(BUILD)/%/obj/sim: $$(wildcard $$*/rtl/*.sv) $$*/tb/tb.sv Makefile
	@mkdir -p $(BUILD)/$*
	$(VERILATOR) --binary $(TB_VFLAGS) --top-module tb -Mdir $(BUILD)/$*/obj -o sim \
		$(wildcard $*/rtl/*.sv) $*/tb/tb.sv
	@touch $@
