#!/bin/bash
# Set up a new machine for work on this project. Run it again at any time: it skips what is
# there already.
#
#   scripts/setup.sh            everything for the Rust code and gates G1 to G3
#   scripts/setup.sh --image    also the container image for place and route and gate G4
#   scripts/setup.sh --fpga     also nextpnr, which this project does not use
#   scripts/setup.sh --check    install nothing; say what is there and what is missing
#
# For Debian, Ubuntu or Kali on x86_64, also in WSL. Without a checkout around it, it clones
# the repository into $PLIRON_CIRCT_DIR (default: ~/compilers/pliron-circt).
#
# It compiles nothing. It asks for the password only to install packages with apt, and gh.

set -euo pipefail

TARPAULIN=0.39.0
TARPAULIN_SHA256=96be1112b5ed416d325e02039fed6f6d6b6f30ef2e88c2f7863b01dc09a22091
GH=2.108.0
GH_SHA256=09e70fd99387e52be0194131aafbac111d3404970ccc0a936f77654bba5f691e
REPOSITORY=https://github.com/KwachOjunga/pliron-circt.git

image=0 fpga=0 check=0
for arg in "$@"; do
    case "$arg" in
        --image) image=1 ;;
        --fpga) fpga=1 ;;
        --check) check=1 ;;
        *)
            sed -n '2,/^$/s/^# \{0,1\}//p' "$0"
            [ "$arg" = --help ] && exit 0
            exit 2
            ;;
    esac
done

step() { printf '\n== %s\n' "$*"; }
die() {
    echo "error: $*" >&2
    exit 1
}
has() { command -v "$1" > /dev/null 2>&1; }

[ "$(uname -sm)" = "Linux x86_64" ] || die "the pinned tools are for Linux on x86_64"
[ "$(id -u)" != 0 ] || die "run it as your own user, not as root"
export PATH="$HOME/.cargo/bin:$PATH"

# gcc links, and Verilator uses it too.
packages=(build-essential ca-certificates curl git python3 verilator zstd)
if [ "$image" = 1 ] && ! has docker; then
    packages+=(podman)
fi

if [ "$check" = 1 ]; then
    missing=0
    look() {
        if "${@:2}" > /dev/null 2>&1; then
            echo "ok       $1"
        else
            echo "missing  $1"
            missing=1
        fi
    }
    for program in gcc make curl git gh python3 verilator cargo rustfmt cargo-clippy cargo-tarpaulin; do
        look "$program" has "$program"
    done
    root="$(cd "$(dirname "$0")/.." && pwd)"
    if [ -f "$root/flow/tools.sh" ]; then
        source "$root/flow/tools.sh"
        look "yosys, abc, eqy" test -x "$YOSYS" -a -x "$ABC" -a -x "$EQY"
        look "iverilog" test -x "$SUITE_DIR/bin/iverilog"
        look "sky130 cells" test -d "$SKY130_HD/lib"
        look "benchmarks" test -d "$TOOLS_DIR/benchmarks"
        [ "$fpga" = 0 ] || look "nextpnr" test -x "$SUITE_DIR/bin/nextpnr-ice40"
        [ "$image" = 0 ] || look "image" "$root/flow/image.sh" exists
    fi
    look "a git identity" git config user.email
    look "a GitHub login" gh auth status
    exit "$missing"
fi

# The disk of WSL grows on the drive of Windows, so that one can be full while df says that
# there is room here. The image unpacks to several times its download.
need=5
[ "$image" = 0 ] || need=25
for disk in "$HOME" /mnt/c; do
    [ -d "$disk" ] || continue
    free="$(df --output=avail -B1G "$disk" | tail -1 | tr -d ' ')"
    if [ "$free" -lt "$need" ]; then
        echo "warning: $disk has $free GB free; this and one build need about $need GB"
    fi
done

step "Packages"
installed() { dpkg-query -W -f '${Status}' "$1" 2> /dev/null | grep -q 'ok installed'; }
wanted=()
for package in "${packages[@]}"; do
    installed "$package" || wanted+=("$package")
done
if [ "${#wanted[@]}" = 0 ]; then
    echo "all there"
else
    has apt-get || die "no apt-get here: install these yourself: ${wanted[*]}"
    sudo apt-get update
    sudo apt-get install -y "${wanted[@]}"
fi

downloads="$(mktemp -d)"
trap 'rm -rf "$downloads"' EXIT

# For pull requests. Kali has no package for it.
if ! has gh; then
    archive="$downloads/gh.tar.gz"
    curl -fsSL --retry 3 -o "$archive" \
        "https://github.com/cli/cli/releases/download/v$GH/gh_${GH}_linux_amd64.tar.gz"
    echo "$GH_SHA256  $archive" | sha256sum --check --quiet
    tar -xzf "$archive" -C "$downloads"
    sudo install "$downloads/gh_${GH}_linux_amd64/bin/gh" /usr/local/bin/gh
fi

step "Rust"
# The stable toolchain, as in CI. The minimal profile leaves out 700 MB of documentation.
if has rustup; then
    rustup toolchain install stable --profile minimal --component clippy,rustfmt
else
    curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$downloads/rustup.sh" https://sh.rustup.rs
    sh "$downloads/rustup.sh" -y --profile minimal --default-toolchain stable \
        --component clippy --component rustfmt
fi

# For the coverage in pre-ci.sh.
if ! has cargo-tarpaulin; then
    archive="$downloads/tarpaulin.tgz"
    curl -fsSL --retry 3 -o "$archive" \
        "https://github.com/xd009642/tarpaulin/releases/download/$TARPAULIN/cargo-tarpaulin-x86_64-unknown-linux-gnu.tar.gz"
    echo "$TARPAULIN_SHA256  $archive" | sha256sum --check --quiet
    mkdir -p "$HOME/.cargo/bin"
    tar -xzf "$archive" -C "$HOME/.cargo/bin" cargo-tarpaulin
fi
cargo --version
cargo-tarpaulin --version

step "Repository"
root="$(cd "$(dirname "$0")/.." && pwd)"
if [ ! -f "$root/flow/versions.lock" ]; then
    root="${PLIRON_CIRCT_DIR:-$HOME/compilers/pliron-circt}"
    if [ ! -f "$root/flow/versions.lock" ]; then
        mkdir -p "$(dirname "$root")"
        git clone "$REPOSITORY" "$root"
    fi
fi
cd "$root"
echo "$root"
cargo fetch --locked

step "Yosys, ABC, eqy, Icarus Verilog and the sky130 cells"
PLIRON_CIRCT_FPGA="$fpga" flow/fetch-tools.sh
flow/fetch-benchmarks.sh
flow/verify-tools.sh

if [ "$image" = 1 ]; then
    step "OpenROAD, OpenSTA, KLayout, Magic and Netgen"
    flow/image.sh exists || flow/image.sh pull
    flow/image.sh doctor
fi

step "Done"
if ! git config user.email > /dev/null; then
    echo "Git does not know you yet:"
    echo "  git config --global user.name '<name>'"
    echo "  git config --global user.email '<email>'"
fi
gh auth status > /dev/null 2>&1 || echo "To push: gh auth login, and then gh auth setup-git"
memory="$(awk '/^MemTotal/ { print int($2 / 1048576) }' /proc/meminfo)"
if [ "$memory" -lt 12 ]; then
    echo "With $memory GB of memory, build with fewer jobs: export CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0"
fi
echo "Open a new terminal, or: . \"\$HOME/.cargo/env\""
echo "Where the work stands: $root/docs/status.md"
