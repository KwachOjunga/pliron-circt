# Where the work stands

Written on 28 December 2026, before a move to a new machine. Delete or rewrite this file when it no longer helps.

## Set up a machine

On Debian, Ubuntu or Kali, also in WSL:

```bash
sudo apt-get update && sudo apt-get install -y git gh
```

```bash
git clone https://github.com/KwachOjunga/pliron-circt.git ~/compilers/pliron-circt
```

```bash
~/compilers/pliron-circt/scripts/setup.sh
```

| Tool | For | Comes from |
|---|---|---|
| Rust (stable), clippy, rustfmt, cargo-tarpaulin | building, `pre-ci.sh` | `setup.sh` |
| Verilator | gate G1, reference designs | `setup.sh`, with apt |
| Yosys, ABC, eqy, Icarus Verilog | gates G2 and G3, mapping | `setup.sh`: pinned in `flow/versions.lock`, 1.3 GB in `~/.cache/pliron-circt` |
| sky130 cells, benchmark circuits | mapping | `setup.sh`: pinned, 43 MB |
| OpenROAD, OpenSTA, KLayout, Magic, Netgen | place and route, gate G4 | `setup.sh --image`: a container image, 1.2 GB to download and several times that on disk |
| nextpnr | nothing here: it is for FPGAs, and this project places and routes with OpenROAD | `setup.sh --fpga` |

CI has the image, so a machine with little space can do without it: push, and read the GDSII jobs.

`setup.sh --check` says what is missing. It cannot restore the login to GitHub: `gh auth login`, then `gh auth setup-git`.

**With 8 GB of memory**, this kept WSL running during builds:

```bash
export CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
```

- Run one cargo command at a time. The tests of `tools/irsim` need the most: name one with `--test`, such as `--test g3`.
- In WSL, watch the free space of drive C:. The disk of WSL grows there and does not shrink by itself.
- `CARGO_INCREMENTAL=0` also avoids a crash that `nightly-2026-11-11` had ("Found unstable fingerprints").

## The issues

001 to 037 are merged. The order is in [issues/README.md](../issues/README.md).

| Issue | Branch | State |
|---|---|---|
| 038: timing analysis and drive strengths | `gate-sizing`, [PR 53](https://github.com/KwachOjunga/pliron-circt/pull/53) | Done. All tests passed on the old machine. Its job `GDSII (R1)` compares our timer with OpenSTA for the first time: when it passes, tick the boxes of the issue. |
| 039: enable flops, scan flops, clock gates | `special-cells`, [PR 54](https://github.com/KwachOjunga/pliron-circt/pull/54), a draft | Written, not tested. The PR lists what is left. Merge 53 first. |
| 040: structural choices, adder cells, supergates | none | Next |

## Design decisions of 039

- **Enables come before the mapping of the logic**, on the strict AIG, since a mapper would hide the multiplexer inside other cells. The mappers therefore accept cells that are there already (`check_form_with`).
- **An enable flop is used only where it is smaller** than a plain flop and the cheapest multiplexer that our own mapper finds: 30.03 against 31.28 µm² in sky130.
- **The order of the flops stays**, because gate G3 pairs them by order.
- **A clock gate never becomes logic**, since that could let a glitch through.
- **Left out, because sky130 gains nothing:** flops with both Q and QN, with both clear and preset, and moving a synchronous reset around an enable flop. sky130 has no flop with an enable and an asynchronous reset.
- **Synchronizers wait** for the `seq` ops of step P5-2 in the [industrial plan](plans/industrial_scale_workplan.md).

## Small things that are open

- `issues/031-m1-release.md` and section 6 of the [GDSII plan](plans/gdsii_flow_workplan.md) have boxes that are not ticked: CI now takes R1 to R5 through every gate.
- `make -C designs/R<n> gds` does not use our own mapper and sizing yet.
- The `sv` lowering ignores the memory policies, and the SystemVerilog printer has no `seq.from_reset` and `seq.to_reset`.
- Memory macros are a stub.
- R5 has only 0.15 ns of slack at the slow corner.
