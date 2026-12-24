# The targets of each design. Its Makefile includes this file.
#
#   make gds         from Verilog to ../../out/<design>, through every gate
#   make check-gds   check the checksums and the proofs of that directory again

DESIGN := $(notdir $(CURDIR))

.PHONY: gds check-gds

gds:
	../../flow/gds.sh $(DESIGN)

check-gds:
	../../flow/check-gds.sh $(DESIGN)
