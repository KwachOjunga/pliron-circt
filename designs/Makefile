# Reference design corpus R1–R5. See README.md.
#
#   make sim          build and run every testbench in Verilator
#   make lint         lint every design's RTL on its own (verilator -Wall)
#   make sim-R3       one design (also lint-R3)
#   make sim SEED=7   another random seed (default 1)
#   make clean

DESIGNS := R1 R2 R3 R4 R5
SEED ?= 1
VERILATOR ?= verilator
BUILD := build
VFLAGS := --timing --timescale 1ns/1ps -Wall -j 0
# The RTL must be clean under -Wall (see `lint`). Testbench-only style
# warnings vary between Verilator versions, so they are reported but do not
# fail the simulation build.
TB_VFLAGS := $(VFLAGS) -Wno-fatal

# The top module of a design, read from its config.toml.
top = $(shell sed -n 's/^top *= *"\(.*\)"/\1/p' $(1)/config.toml)

.PHONY: sim lint clean $(addprefix sim-,$(DESIGNS)) $(addprefix lint-,$(DESIGNS))

sim: $(addprefix sim-,$(DESIGNS))
lint: $(addprefix lint-,$(DESIGNS))

$(addprefix sim-,$(DESIGNS)): sim-%: lint-%
	@mkdir -p $(BUILD)/$*
	$(VERILATOR) --binary $(TB_VFLAGS) --top-module tb -Mdir $(BUILD)/$*/obj -o sim \
		$(wildcard $*/rtl/*.sv) $*/tb/tb.sv
	$(BUILD)/$*/obj/sim +seed=$(SEED) +trace=$(BUILD)/$*/trace.txt

$(addprefix lint-,$(DESIGNS)): lint-%:
	$(VERILATOR) --lint-only -Wall --top-module $(call top,$*) $(wildcard $*/rtl/*.sv)

clean:
	rm -rf $(BUILD)
