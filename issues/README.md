# Sequenced issues

## Objective

Make `pliron-circt` the semantic IR that **existing Verilog/SystemVerilog
designs are imported into** and lowered **downward** to silicon:

```text
Verilog/SV ─► sv ─► hw / comb / seq ─► synth (AIG) ─► netlist (library cells) ─► OpenROAD ─► GDSII
```

**Milestone M1** produces DRC-clean, LVS-clean, timing-clean GDSII on the
open sky130 PDK for reference designs R1–R5. Every stage is formally proven
equivalent to the source RTL.

**Milestone M2** replaces ABC with an in-house technology mapper.

**Milestone M3** grows the layers to industrial scale: multi-million-gate,
multi-clock and low-power designs, DFT, handoff to commercial tools, and
signoff-grade assurance.

Each issue ends with a working, tested state, and each one moves the project
one step closer to that objective.

## Source documents

- [docs/plans/gdsii_flow_workplan.md](../docs/plans/gdsii_flow_workplan.md): M1
- [docs/plans/technology_mapping_workplan.md](../docs/plans/technology_mapping_workplan.md): M2
- [docs/plans/industrial_scale_workplan.md](../docs/plans/industrial_scale_workplan.md): M3
- [docs/synth_dialect.md](../docs/synth_dialect.md), [docs/netlist_dialect.md](../docs/netlist_dialect.md): dialect specs
- [docs/soundness_audit.md](../docs/soundness_audit.md): audit finding IDs (C*, H*, M*)

## Structure

| Range | Milestone | Stage |
|---|---|---|
| 001–008 | M1 | C. Frontend: Verilog → `hw`/`comb`/`seq`, gate G1, then fuzzing of the whole pipeline |
| 009–016 | M1 | D. Synthesis: `synth` dialect, lowering, verification tools, AIGER, gate G2 |
| 017–023 | M1 | E. Mapping and netlist: `netlist`, Liberty, ABC bridge, gate G3 |
| 024–031 | M1 | F. Physical: toolchain image, SDC, ORFS, closure, gate G4, release |
| 032–042 | M2 | Owning technology mapping (T0–T7) |
| 043–055 | M3 | Industrial-scale epics (P1–P10, plus the debug SV printer) |

Stages A (foundations) and B (core soundness) are complete.

**Completed work is not listed.** Twelve issues from the original set are done
and have been removed: making `pre-ci.sh` pass, gating `test_support`, total
verifiers (audit H1), checked width arithmetic (H2, H9), deep
`validate_module` (H3), the fold fixes (C7, C8), running `pre-ci.sh` in CI
with a feature matrix (M11, PR #10), the reference design corpus
(`designs/R1`–`R5`), type classification (H5, H8 and part of H12,
[docs/type_classes.md](../docs/type_classes.md)), module signatures with
instance checking (M3), combinational-cycle checking (H6), and the `seq`
state contract (constant asynchronous reset values, memory addressing and
provenance). See the follow-up sections of
[docs/soundness_audit.md](../docs/soundness_audit.md).

**Tools arrive when they are first needed.** Until issue 014 the only external
tool is Verilator. Issue 014 adds the small verification set (Yosys, ABC,
`eqy`, the `sky130_fd_sc_hd` cell library). The full place-and-route image
(about 10 GB, issue 024) is only needed from SDC generation onward, and is
built in CI. Its draft is parked on branch `toolchain-pin`.

**Ordering rule.** An issue depends only on lower-numbered issues, so the
numbers are a valid order to solve them in. Issues whose dependencies are all
done can be worked on in parallel. See [INDEX.md](INDEX.md) for the dependency
column.

**Numbering.** `#NNN` in these files is the local sequence number, not a GitHub
issue number. When the issues are filed on GitHub, keep the `NNN` prefix in
each title, so the cross-references stay readable.

## Filing on GitHub

Each file is a ready-made issue body: the first line is the title, the rest is
the body. To file them in order:

```bash
for f in issues/[0-9][0-9][0-9]-*.md; do
  title=$(head -1 "$f" | sed 's/^# //')
  tail -n +2 "$f" | gh issue create --title "$title" --body-file - --label "from-workplan"
done
```

Create the milestones and labels first (`gh label create`, or in the web UI).
Then set each issue's milestone from the **Milestone** line in its file.

## Regenerating

The files were generated from the work plans. If a plan changes, edit the
affected issue files directly. They are now the source of truth.
