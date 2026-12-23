# Where the pinned tools are. Source this file; it only sets variables:
#
#   YOSYS, ABC, EQY,
#   VERILATOR_PINNED      the programs
#   SKY130_HD             the directory with lib/ and verilog/
#
# They live in $PLIRON_CIRCT_TOOLS (default: ~/.cache/pliron-circt), outside
# the repository. Each version has its own directory, so changing the lock file
# never mixes two versions.
#
# The suite is not put on PATH, because it also has its own verilator and
# python3, which would replace the ones of the system.

FLOW_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
while IFS='=' read -r key value; do
    case "$key" in
        '' | \#*) ;;
        *) printf -v "$key" '%s' "$value" ;;
    esac
done < "$FLOW_DIR/versions.lock"

TOOLS_DIR="${PLIRON_CIRCT_TOOLS:-$HOME/.cache/pliron-circt}"
SUITE_DIR="$TOOLS_DIR/oss-cad-suite-$OSS_CAD_SUITE"
SKY130_HD="$TOOLS_DIR/sky130_fd_sc_hd-${OPEN_PDKS_COMMIT:0:12}"
YOSYS="$SUITE_DIR/bin/yosys"
ABC="$SUITE_DIR/bin/yosys-abc"
EQY="$SUITE_DIR/bin/eqy"
VERILATOR_PINNED="$SUITE_DIR/bin/verilator"
