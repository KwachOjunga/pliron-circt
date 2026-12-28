#!/bin/bash
# Download and unpack the tools pinned in flow/versions.lock (make tools).
#
# Does nothing for a tool that is already there. An archive is used only if its
# checksum matches, and is deleted once it is unpacked. Needs curl, tar,
# sha256sum, and zstd or Python 3.14.
#
# With PLIRON_CIRCT_FPGA=1 the suite keeps nextpnr and the data of the FPGAs, which this
# project does not use. If the suite is there without them, it is downloaded again.

set -euo pipefail
source "$(dirname "$0")/tools.sh"

if [ "$(uname -sm)" != "Linux x86_64" ]; then
    echo "error: the pinned tools are for Linux on x86_64, not $(uname -sm)" >&2
    exit 1
fi
mkdir -p "$TOOLS_DIR/downloads"

# fetch <url> <sha256> <file>
fetch() {
    if ! echo "$2  $3" | sha256sum --check --status 2> /dev/null; then
        echo "downloading $1"
        curl --fail --location --silent --show-error --retry 3 --output "$3" "$1"
        if ! echo "$2  $3" | sha256sum --check --status; then
            echo "error: $3 does not have the checksum in flow/versions.lock" >&2
            exit 1
        fi
    fi
}

# Unpack into a temporary directory and rename it, so that a directory with the
# final name is always complete.
staging="$(mktemp -d "$TOOLS_DIR/unpack.XXXXXX")"
trap 'rm -rf "$staging"' EXIT

# Without FPGA place and route, waveform viewers and VHDL. This saves almost 40% of the
# space.
leave_out=(--exclude='*/surfer' --exclude='*ghdl*' --exclude='*gtkwave*' --exclude='*/examples')
needed=(iverilog)
if [ "${PLIRON_CIRCT_FPGA:-0}" = 1 ]; then
    needed+=(nextpnr-ice40)
else
    leave_out+=(--exclude='*nextpnr*' --exclude='*/icebox' --exclude='*/trellis'
        --exclude='*prjoxide*')
fi

# Not only the directory: an older copy of this script left out Icarus Verilog.
complete=1
for program in "${needed[@]}"; do
    [ -x "$SUITE_DIR/bin/$program" ] || complete=0
done
if [ "$complete" = 0 ]; then
    archive="$TOOLS_DIR/downloads/oss-cad-suite-$OSS_CAD_SUITE.tgz"
    fetch "$OSS_CAD_SUITE_URL" "$OSS_CAD_SUITE_SHA256" "$archive"
    echo "unpacking the OSS CAD Suite into $SUITE_DIR"
    tar -xzf "$archive" -C "$staging" "${leave_out[@]}"
    rm -rf "$SUITE_DIR"
    mv "$staging/oss-cad-suite" "$SUITE_DIR"
    rm "$archive"
fi

if [ ! -d "$SKY130_HD" ]; then
    archive="$TOOLS_DIR/downloads/sky130_fd_sc_hd-$OPEN_PDKS_COMMIT.tar.zst"
    fetch "$SKY130_HD_URL" "$SKY130_HD_SHA256" "$archive"
    echo "unpacking sky130_fd_sc_hd into $SKY130_HD"
    unzstd_stream() {
        if command -v zstd > /dev/null; then
            zstd --decompress --stdout "$1"
        else
            python3 -I -c 'import compression.zstd, shutil, sys
with compression.zstd.open(sys.argv[1]) as f:
    shutil.copyfileobj(f, sys.stdout.buffer)' "$1"
        fi
    }
    hd=sky130A/libs.ref/sky130_fd_sc_hd
    # The typical corner, and the slow and fast ones used for signoff.
    unzstd_stream "$archive" | tar -x -C "$staging" \
        "$hd/verilog/primitives.v" \
        "$hd/verilog/sky130_fd_sc_hd.v" \
        "$hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" \
        "$hd/lib/sky130_fd_sc_hd__ss_100C_1v60.lib" \
        "$hd/lib/sky130_fd_sc_hd__ff_n40C_1v95.lib"
    mv "$staging/$hd" "$SKY130_HD"
    rm "$archive"
fi
echo "the pinned tools are in $TOOLS_DIR"
