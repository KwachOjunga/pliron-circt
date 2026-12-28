# 039: Sequential and special cells: enable flops, ICGs, scan flops, synchronizers, complex gates

- **Milestone:** M2: Own technology mapping
- **Labels:** `mapping`, `tech-mapping`
- **Depends on:** #038 `tm-sizing-buffering`
- **References:** `docs/plans/technology_mapping_workplan.md T4-1..T4-5`

## Context

See the referenced phase of the technology-mapping work plan. ABC remains the oracle and the fallback.

## Scope

- [x] Generalize register mapping: flops with an enable (`map_enables`) and scan flops.
- [x] Clock-gate cells (`map_clock_gates`).
- [x] XOR, MUX and AOI/OAI cells: the cover matches them like any other cell since #036.
- [ ] `dont_touch` synchronizers: they wait for the `seq` ops of step P5-2 of the industrial plan, in #049.
- [ ] Adder cells with two outputs: moved to #040.

## Acceptance criteria

- [x] Every register idiom maps to the cheapest legal cell. In `sky130_fd_sc_hd` this is never a flop
      with an enable: a plain flop with an `o21ai` and a `nand2` is smaller. See "Flops with an enable" in
      `docs/netlist_dialect.md`.

## What this unlocks

The next step toward an in-house mapper that matches or beats ABC.
