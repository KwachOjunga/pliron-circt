# Soundness Audit — core dialect crate (`hw`, `comb`, `seq`, `sv`)

| Pass | Date | Revision | Notes |
|---|---|---|---|
| 1 | 2026-11-26 | `bin-parser` @ `feb89f3` | First pass: C1–C9, H1–H7, M1–M12 |
| 2 | 2026-11-27 | `main` @ `5e1d307` | Re-check of every pass 1 finding, plus new findings C10–C11, H8–H12, M13–M17 |

`v-parser/` is out of scope for both passes.

**Scope.** All of `src/`: types, ops, verifiers, validation, cycle detection,
constant evaluation, canonicalization, the SV lowering, and the printer.

**Method.** I read the code and then checked the claims with runtime probes.
The probes ran against a scratch copy of the crate, with the private `comb`
modules made `pub(crate)` and an extra test module added. Findings marked
**[confirmed]** were reproduced, and the observed output is quoted. Unmarked
findings come from reading the code. In pass 2, each pass 1 finding was
re-checked by running its `#[ignore]`d regression test (`cargo test -- --ignored`).
All 15 of those tests still fail.

**Memory safety.** The main crate has no `unsafe`. The only `unsafe` in the
workspace is `memmap2::Mmap::map` in `v-parser/src/passes/pass2_load.rs:67`,
which is out of scope. The problems below are about *semantic soundness*
(wrong hardware, verifier bypasses) and *robustness* (panics, stack overflow
or resource exhaustion on input the parser accepts). None of them cause
undefined behaviour in Rust.

Severity key:
- **Critical**: silently produces wrong hardware or a wrong analysis result.
- **High**: crashes the verifier, lets invalid IR pass verification, or exhausts resources.
- **Medium**: a gap in the semantic contract that AGENTS.md requires to be explicit.

---

## Follow-up: lint cleanup (after pass 2)

Making `./pre-ci.sh` pass (`clippy -D warnings` with the panic-path lints in
`Cargo.toml`) removed every `unwrap`, `expect`, `panic!`, unchecked index and
unchecked arithmetic from library code. That closed these findings, and their
regression tests now run without `#[ignore]`:

| ID | How it was closed |
|---|---|
| **H1** | Verifiers return `verify_err!` instead of `expect`. `KNOWN_PANICKING_OPS` is empty. Attribute accessors return `Result`. |
| **H2** | Width, count and offset arithmetic uses `checked_*` and reports overflow. |
| **H3** | `validate_module` calls `verify_op` before reading nested attributes. |
| **H9** | `attr_utils::attr_u64` rejects attributes that do not fit in 64 bits, or that are negative and signed. It is used by the verifiers, canonicalization, the folder and the printer. |
| **C7** | `concat`, `extract` and `replicate` are built from `APInt` shifts and ORs, with no string round trip. |
| **C8** | Shift amounts are compared with the width in `APInt` before shifting. |
| **M17** | `test_support` is `#[cfg(test)]`. |
| **M11** | `comb` declares `hw`, and `sv` declares `hw` and `seq`, as feature dependencies. `hw::validation` needs `sv`. Every single-feature build passes clippy and tests (`ci/check-features.sh`, run by `pre-ci.sh` and by a CI matrix job). |
| **H5, H8** | `TypeClassInterface` (`src/type_class.rs`, `docs/type_classes.md`) classifies every type as data, clock, reset, storage or reference. Bit-reinterpreting ops, aggregates, `comb.mux` and registers accept data only. `hw.constant` must be an integer type, and an unknown bitwidth is an error. |
| **H12** (partly) | `comb.mux`, `hw.wire`, aggregates and registers reject `!seq.mem`. A memory handle can still be a module port or reach `hw.output`; that rule moves to the `seq` contract issue. |
| **M3** | `hw.module` and `hw.module_extern` carry an `!hw.module_type` signature that names and types every port. `hw.output` must terminate an `hw.module` and match its outputs. `hw.instance` is checked against its callee through the nearest symbol table, and `validate_design` checks duplicates, unresolved callees, port types and recursive instantiation for modules and externs. |
| **H6** | `hw.module`'s verifier rejects every combinational cycle (`src/hw/cycles.rs`). Ops are assumed combinational unless they implement `StateBoundaryInterface` (`src/state_boundary.rs`) and say the path through an operand stops there (registers, registered memory reads; an asynchronous reset does not stop it). The name-based allowlist is gone, so `hw.wire`, aggregates, `sv` expressions and every future op are covered. `hw.instance` is still treated as combinational from every input to every output. |
| **H4** (partly) | The cycle search is iterative: a 100,000-op chain verifies and a 100,000-op cycle is reported without overflowing the stack. The SV printer's `render_expr` still recurses, but the verifier now rejects the cyclic `sv` expressions that made it loop forever. Deep acyclic expression chains remain for the printer issue (H10). |
| **H12** (rest), **M5** (partly) | `seq.hlmem_read` and `seq.hlmem_write` take their memory directly from a `seq.hlmem`, and no module or extern port may carry a `!seq.mem`, so a memory handle always names one memory. Addresses must be signless and at least `ceil(log2(depth))` bits, depth must be positive, and out-of-bounds accesses are defined (`docs/seq_dialect.md`). `seq.firreg` with an asynchronous reset requires a constant reset value. Still open in M5: initial values, enables and cross-clock port checks. |
| **H11** | `lower_module` runs every check before changing the module, so a failed lowering leaves it unchanged. |

API changes: the attribute accessors on `comb`, `hw`, `seq` and `sv` ops
(`predicate`, `low_bit`, `count`, `instance_name`, `module_name`, `name`,
`target`, `operator`, `value`, `width`, `is_async_reset`, `reset_polarity`,
`read_during_write`) now return `pliron::result::Result`. `comb` constructors
no longer assert operand widths; the verifier is the single authority (M16).
`cargo test -- --ignored` now lists 14 open tests.

## Pass 2 status summary

| ID | Status at `5e1d307` | Change since pass 1 |
|---|---|---|
| **C1** | **Fixed** in `167bbef` | Dispatch now compares dialect *and* name. It is still string-based, though, and `check_comb_cycles` is still dead code (see H6). The C1 regression tests listed in pass 1 were missing and have now been restored. |
| C2, C3, C5, C6, C9 | Open | Unchanged. Their regression tests still fail. |
| C4 | Open, **wider** | Memory read results dangle too, not only registers. |
| C7, C8 | Open, **no longer gated by C1** | `fold_comb_op` now dispatches, so these wrong folds are reachable in-crate. Nothing public calls the folder yet. |
| H1 | Open | The ratchet still lists 23 panicking verifiers. |
| H2 | Open, **changed** | `[profile.release] overflow-checks = true` (`5e1d307`) turns the release-mode silent acceptance into a panic. Width overflow is still not *diagnosed*, and H9 is a new silent path around it. |
| H3, H4, H5, H7 | Open | H5 also has an inverse direction (see H8). |
| H6 | Open, **partly improved** | With C1 fixed, direct `comb` self-loops are now detected (probe below). Cycles through `hw.wire` and the other unlisted ops are still missed. The function is still private and never called. |
| M1–M10 | Open | |
| M11 | Open, **worse** | The `seq`-only build now fails too, because of `test_support` (see M17). |
| **M12** | **Fixed** in `1c098a3` | The swap and operand-count panics are gone. The `to_u64()` truncation part is now tracked as H9. |

Probe for H6 after the C1 fix:
`self-loop add: verify_op = Ok(()), check_comb_cycles = Err("combinational cycle detected involving operation 'add'")`.

---

## Critical

### C1. Name-based dispatch was dead — **fixed in `167bbef`**
`Operation::get_opid(..).name` is `"add"`, not `"comb.add"`, so every match on
`"comb.*"` / `"hw.*"` used to fail. The sites in `cycles.rs`,
`canonicalization.rs` and `eval.rs` now compare `id.dialect` and `id.name`
separately. Two problems remain:

- Dispatch is still by string (`format!("{dialect}.{op}")`), not by
  `Operation::get_op::<T>` or an interface (AGENTS.md §24). A renamed op
  fails silently in the same way again.
- `canonicalization`, `eval` and `cycles` are still private, and nothing in the
  public API calls them.

### C2. The SV printer emits no output ports [confirmed]
`render_module` (`src/sv/printer.rs:337-355`) writes only the block arguments as
`input`s and skips `hw.output`. Every emitted module has no outputs. The cause
is in the IR: `hw.module` records no output signature anywhere (see M3).

### C3. No operator precedence in emitted expressions [confirmed]
`render_expr` (`printer.rs:40-101`) joins sub-expressions with no parentheses.
`(a + b) * c` is emitted as `assign y = a + b * c;`, which computes a different
function. The same applies to nested mux and to unary operators.

### C4. Lowered state leaves dangling references [confirmed, wider in pass 2]
Lowering names each new SV target either from the source result's debug name or
from a generated `state_N` / `read_data_N`. Consumers are printed with
`value_name()`, which falls back to `unique_name`. Neither side is rewired.
Pass 2 shows that memory reads have the same bug:
```
wire [7:0] q;
logic [7:0] read_data_2;
assign q = v6;            // v6 is the seq.hlmem_read result, never declared
...
always_ff @(posedge clk) begin
  read_data_2 <= memory_0[a0];
end
```
The generated ordinal is also shared between reads and writes, so the first
read can be called `read_data_2`.

### C5. The printer silently drops unlowered state and `sv.case` [confirmed]
`printer.rs:472-486` skips `seq.compreg`, `seq.firreg`, `seq.hlmem*` and
`sv.case` without an error. A register printed before lowering vanishes. An
`sv.case` (which has no arms in the IR at all) is always dropped.

### C6. The memory read-during-write policy is lost in lowering [confirmed]
`sv.mem_decl` has no `read_during_write` attribute, and the printer always emits
a registered read, which behaves as read-first. A `write-first` memory is
emitted with read-first behaviour (AGENTS.md §16, §27).

### C7. Folding `concat` / `extract` / `replicate` always returns 0 [confirmed]
`eval.rs:366-369, 395, 414-417` round-trip the result through
`Awi::to_string()` and then `APInt::from_str(.., radix 10)`. The parse fails,
and `unwrap_or_else(|_| APInt::zero(..))` silently substitutes zero. Since C1
was fixed, `fold_comb_op` reaches these paths: the `fold_concat_on_real_ir` test
folds a real `comb.concat` to 0. Replace the string round-trip with direct bit
construction, and never default to a value on failure.

### C8. Folding shifts by 2^64 or more gives wrong results [confirmed]
pliron's `APInt::shl/lshr/ashr` read the shift amount with `to_usize()`, which
truncates it. `shl(1:i128, 2^64)` gives 1 instead of 0. Clamp the amount
(`if shift ≥ width → 0 / sign-fill`) before calling into APInt.

### C9. SystemVerilog injection through names [confirmed]
Target attributes, value debug names, module symbols and instance names are
emitted raw. `validate_module` accepts `"y = 0; initial $finish; wire z"` as an
assign target. Validate or escape every emitted identifier, and reject SV
keywords.

### C10. Multiple memory write ports emit multiply-driven `always_ff` [confirmed, new]
Each `seq.hlmem_write` becomes its own `always_ff` process
(`lowering.rs:260-292`, `printer.rs:257-267`). Two write ports to one memory
emit two processes that both assign `memory_0`:
```
always_ff @(posedge clk) begin
  if (we)
    memory_0[a0] <= d;
end
always_ff @(posedge clk) begin
  if (we)
    memory_0[a1] <= d;
end
```
IEEE 1800 §9.2.2.4 forbids writing a variable from more than one `always_ff`.
Strict tools reject the file. Tools that accept it give the two processes a
scheduling race: when `a0 == a1`, the stored value depends on process order.
This is a nondeterministic write conflict that the IR never defined (§16
"multi-port conflicts"). `validate_module` accepted this module. Its conflict
check compares only SSA address identity (M6), and here the addresses are
different values. **Fix:** emit all write ports of one memory into a single
process in a defined priority order, and add a write-conflict policy to
`seq.hlmem` next to `read_during_write`.

*Update (issue 012):* `seq.hlmem` now has the `write_conflict` policy. The `sv`
lowering still ignores it, so the finding stays open.

### C11. Declarations are merged by name, so widths and directions are silently wrong [confirmed, new]
`render_module` declares each target name once, and the first declaration wins
(`declared_names.insert`, `printer.rs:372-427`). Input port names are in the
same set. Neither the printer nor `validate_module` checks that later uses agree
with that declaration. `validate_module` returned `Ok` for this module, and the
printer produced:
```
module top (
  input logic [15:0] a,
  input logic clk
);
wire [7:0] x;        // sv.wire_decl "x" : i8
logic logic c2;      // see M13
assign x = a;        // sv.assign "x" of an i16: silently truncated to 8 bits
assign a = a;        // sv.assign "a": drives an *input port*
always_comb begin
  c2 = clk;          // a clock emitted as ordinary data (see H5)
end
endmodule
```
The cause is that `validate_module`'s uniqueness set covers `sv.assign`,
`sv.always_comb`, `sv.logic_decl`, `sv.mem_decl`, `sv.mem_read` and
`sv.always_ff*`, but leaves out:
- `sv.wire_decl`, `sv.reg_decl`, `sv.bpa`, `sv.nba`, `sv.case`;
- the module's input port names;
- instance names, which share one namespace with signals in SV.

It also never checks that a declared type matches the type of the value
assigned to that name. **Fix:** move SV names to symbols (M7). Until then,
check every name-introducing op against one namespace that includes ports, and
require the types to match.

---

## High

### H1. Verifiers panic on missing attributes instead of returning errors [confirmed]
`comb.icmp` / `comb.extract` / `comb.replicate` use
`.ok_or_else(|| verify_err!(..)).unwrap()`. Every `sv.*` verifier, plus
`seq.firreg` and `seq.hlmem`, uses `.expect(..)` inside `verify`. Text that is
missing an attribute crashes the compiler. `tests/verifier_totality.rs` still
lists 23 such ops.

### H2. Width arithmetic overflows in verifiers [confirmed, changed]
The sites are unchanged: `in_w * count` (`comb/ops.rs:1588`),
`low_bit + res_w` (`comb/ops.rs:1488`), `hw.concat`, `hw.array_concat`, and
`printer.rs` (`low + width - 1`, `depth() - 1`, `width() - 1`). Since
`5e1d307` turned on `overflow-checks = true` in release, the overflow now
*panics* in release builds instead of being accepted. That removes one silent
bypass, but the verifier still crashes instead of reporting an error. Use
`checked_*`, as `hw.slice` already does.

### H3. `validate_module` is shallow, then trusts what it skipped [confirmed]
`validation.rs:28` calls the module's own `Verify` impl, not `verify_op`, and
then `.expect`s the attributes of nested ops. It also scans only the top-level
block.

### H4. Unbounded recursion leads to stack overflow
`hw.module` is a graph region, so `%a = sv.binary_expr %a, %b` is well-formed.
`render_expr` and `dfs_check_cycles` recurse with no visited set.

### H5. Clocks and resets can be laundered into ordinary data [confirmed]
`hw.bitcast(seq.clock → i1)` verifies. `comb.mux` accepts clocks. The clock
check on `sv.assign` looks only at the top-level type. Pass 2 adds:
`sv.always_comb` has no clock or reset check at all (`c2 = clk;` above).

### H6. Combinational cycles are never rejected [partly improved]
`check_comb_cycles` is still `#[allow(dead_code)]` and private, so no verifier
or pass rejects a combinational loop. Since the C1 fix it detects direct `comb`
cycles. The hardcoded allowlist (`cycles.rs:41-52`) still leaves out `hw.wire`,
`hw.array_concat`, `hw.array_inject`, `hw.struct_inject`, `hw.struct_explode`,
`hw.instance` and all `sv.*_expr` ops, so an `add → hw.wire → add` loop is
still missed.

### H7. Lowering is not idempotent [confirmed]
The source `seq.*` ops stay in place, so a second `lower_module` emits every
process again.

### H8. Clocks, resets and state can be fabricated from data [confirmed, new]
This is the inverse of H5. A clock or reset is a resource (AGENTS.md §8), but
every route below passes `Verify`:

| Probe | Result |
|---|---|
| `hw.constant 1 : !seq.clock` | `Ok`. `ConstantOp::verify` checks the width only when the result is a builtin integer (`hw/ops.rs:279`). |
| `hw.bitcast i1 → !seq.clock` / `→ !seq.reset` | `Ok`. Neither type has a width, so the check is skipped. |
| `hw.slice i8[3] → !seq.clock` | `Ok`. The bounds check is skipped for the same reason. |
| `hw.union_create(clk) : union<c: clock, d: i1>` then `hw.union_extract "d" : i1` | `Ok` / `Ok`. Type punning through a union. |
| `seq.compreg(clk, clk) : !seq.clock` | `Ok`. A *register of a clock*. |

The root cause is that `compute_type_bitwidth` returns `None` for resource
types, and callers read `None` as "skip the check". **Fix:** give types a
classification (data / clock / reset / storage / reference) through a type
interface. Make width-reinterpreting ops (`bitcast`, `slice`, `union_*`,
`constant`) and state ops (`compreg`, `firreg`) accept data types only, and
treat an unknown width as an error, not as a pass.

### H9. Integer attributes are truncated to 64 bits, so wrong-width IR verifies and is rewritten [confirmed, new]
`low_bit`, `count` and the SV constant/slice attributes are read with
`APInt::to_u64()`, which keeps only the low 64 bits. The sites are
`comb/ops.rs:1487, 1584`, `hw/ops.rs:642, 674`,
`comb/canonicalization.rs:280, 299`, `comb/eval.rs:549, 562` and
`sv/printer.rs:58-59, 83-84`. The attribute type is never checked to be
unsigned or narrow. Probes:
```
replicate(i4, count = 2^64+1) -> i4 : verify = Ok(())
canonicalize_identities(that replicate) replaced by its input = true
extract(i8, low_bit = 2^64) -> i8   : verify = Ok(())     // read as low_bit 0
hw.slice(i8, low_bit = 2^64) -> i8  : verify = Ok(())
```
The verifier accepts IR with an impossible result width, and the canonicalizer
then rewrites it as though `count == 1`. The same truncation lets a negative
signed attribute (`-1 : si64`) become `u64::MAX`, which then reaches the H2
overflow sites. **Fix:** require these attributes to have a fixed unsigned type
(for example `ui64` or an index type) and check that the value fits, or
convert with a checked `APInt` → `u64` helper that returns an error.

### H10. The printer's output grows exponentially with expression sharing [confirmed, new]
`render_expr` inlines the full expression tree at *every* use
(`printer.rs:40-101`). The IR is a DAG, so the output is the size of the DAG
unfolded into a tree. A chain of 20 `x = x + x` ops (21 IR ops) rendered to
**4,194,376 bytes**. Each extra op doubles it. Any parser input with shared
subexpressions can exhaust memory, which is a denial-of-service risk for a tool
that processes third-party RTL. **Fix:** when an expression value has more
than one use, or its tree passes a size limit, give it a named temporary
(`wire _t = ...;`) and emit the name. Doing this would also fix H4.

### H11. Lowering mutates the module before it fails [confirmed, new]
`lower_module` first calls `lower_module_registers`, which inserts the
`sv.always_ff*` ops, and only *then* checks the memory ports
(`lowering.rs:201, 236-282`). If any memory check fails, the function returns
`Err` with the module already changed. Probe: `lower_module err = "SV lowering
requires a declared source memory"; ops before 5, after 7`. Together with H7, a
caller that retries after fixing the error gets duplicated processes.
**Fix:** collect every plan and validate it first, then mutate, so lowering
either does all of its work or none of it.

### H12. Memory handles are first-class SSA data [confirmed, new]
`!seq.mem` is meant to be a storage resource with identity (§5, §13, §16), but
any op that is generic over types will carry it:
```
comb.mux %sel, %mem1, %mem2 : !seq.mem<16 x i8>   verify = Ok(())
seq.hlmem_write %clk, %muxed_mem, ...             verify = Ok(())
verify_op(module)                                 = Ok(())
```
A memory can also pass through `hw.wire`, `hw.struct_create`, `hw.array_create`,
module ports, `hw.output` and `seq.compreg`. None of these has a hardware
meaning: muxing two memories does not select storage. Lowering rejects it only
at the end (`"SV lowering requires a declared source memory"`), and only after
H11's partial mutation. **Fix:** require the memory operand of
`seq.hlmem_read/write` to be defined directly by `seq.hlmem` (a verifier rule).
Reject resource types in `comb.*`, `hw.wire`, aggregates and ports through the
same type classification as H8.

---

## Medium: semantic contract gaps

**M1. Every type verifier is `"succ"`** (`hw/types.rs`, `seq/types.rs`). This
admits `hw.int<0>`, `hw.array<0 x T>`, `seq.mem<0 x T>` (which then reaches
`depth()-1` in the printer), duplicate struct and union field names (`find`
silently picks the first), `hw.inout<hw.inout<..>>`, and enums whose underlying
type is not an integer or whose variant values do not fit. Pass 2 adds:
- enum variants may repeat a name or an encoding;
- `hw.typealias<@sym, T>` never resolves `@sym` to an `hw.typedecl`, and
  `typedecl` carries no type, so two aliases with the same symbol and different
  inner types are both legal;
- `hw.module_type` exists but `hw.module` does not use it (M3).

**M2. There are two unrelated integer type systems.** `comb` accepts only the
builtin signless `IntegerType`, while `hw.int` exists alongside it with no
conversion between them. `hw.constant 300 : hw.int<4>` passes, and so do the
non-integer results in H8. Signedness is never checked.

**M3. Module interfaces have no contract.** `hw.module` stores no outputs.
`hw.output` is checked against nothing and has no `HasParent`. Instance operand
and result types are never checked against the callee, and
`hw.module_extern` has no ports. `validate_modules` accepts duplicate symbols,
reports an instance of an extern module as unresolved, and does not detect
recursive instantiation.

**M4. `seq.clock` has no identity.** Every clock has the same type, so clock
domain crossings cannot be detected, and the printer hardcodes `posedge`.
`seq.clock_gate` says its result "keeps the input clock's identity", but there
is no identity to keep.

**M5. `seq` state semantics are underspecified.** `compreg` has no initial
value. For `firreg`, an async reset does not require a constant reset value,
and `is_async_reset` is never verified present. The address type, the address
width versus depth, out-of-bounds behaviour and cross-clock ports are all
unchecked. Neither register has an enable. Pass 2 adds: with an async reset and
a non-constant `reset_value`, the emitted
`always_ff @(posedge clk or posedge rst) if (rst) q <= rv;` samples `rv` only on
edges. If `rv` changes while reset is held, the simulated register keeps the old
value, which differs from the IR's "reset loads `reset_value`" semantics.

**M6. Memory conflict and target checks are unreliable.** The same-address
check compares SSA `Value` identity: equal constants are missed, and writes
with mutually exclusive enables are falsely flagged. The `sv.mem_write` target
check depends on op order. C10 shows the result.

**M7. Names are used as identity** (§41.10). SV targets are `StringAttr`s,
generated names can collide with user names, `eliminate_redundant_assign`
depends on debug names, and targets may shadow ports (C11).

**M8. SV expression ops are untyped.** `sv.binary_expr`, `unary_expr`,
`index_expr` (whose verifier returns `Ok`) and `concat_expr` check no operand or
result types. That includes `==`, `<` and `&&`, whose result width is never
checked to be 1. There is no signedness. `sv.constant` values over 64 bits are
truncated (H9), and a 32-bit constant prints as a bare decimal, which SV types
as a *signed* `integer`. `sv.slice_expr` never checks bounds. `sv.bpa` / `sv.nba`
are emitted at module scope. `sv.instance` connects positionally and has no
results.

**M9. Smaller `hw` gaps.** The index operand types of `array_get`,
`array_inject` and `array_slice` are unchecked, and out-of-bounds indexing has
no defined result. `hw.union_create` is documented as "tagged", but the union
has no tag. `param_decl` / `param_value` are stringly typed and never resolved,
and `hierpath` is a free-form string. `compute_type_bitwidth` treats `inout<T>`
as `T`. The `hw.bitcast` error message points users to `comb.zext/sext/trunc`,
which do not exist. `comb` has no extension or truncation ops at all.

**M10. The docs contradict themselves on division by zero.**
`docs/comb_dialect.md:44` says "undefined/all-ones", while `:82` says undefined
and must not be folded. Pass 2 confirmed that the evaluator folds the signed
overflow case consistently with SV: `divs(-128, -1) = -128`, `mods(-128, -1) = 0`.
Document that.

**M11. The feature flags are broken, and it is worse than in pass 1.** Building
with `--no-default-features --features <f>` fails for every `f`: `hw` (5
errors), `comb` (6), `sv` (12), and now `seq` (3) as well. The new `seq`
failure comes from M17.

**M12. Canonicalizer panics — fixed in `1c098a3`.** `binary_operands` now
checks the arity and drops the `Ref` before mutating. The remaining
`to_u64()` part is tracked as H9.

**M13. Non-integer types produce invalid SV declarations** [confirmed, new].
`sv_decl_type` (`printer.rs:124-134`) prefixes the declaration kind to
`sv_type`, and `sv_type` already returns `logic` for clocks and resets. The
result is `logic logic c2;` and `wire logic ...`. Arrays, structs and unions
are printed in pliron syntax (`wire hw.array<4 x i8> x;`). The printer should
reject any type it cannot lower, not print the IR type.

**M14. Union layout is undefined** (new). `hw.union_extract` may read a field of
a different width from the one that was written, and nothing says which bits it
gets (zero-extended, truncated, or MSB-aligned). That is also how H8 launders
clocks. Define the layout or forbid extracting a field other than the one that
was created.

**M15. `hw` ops declare no `SideEffects`** (new). pliron's DCE treats an op
without `SideEffects` as effectful, so dead `hw.bitcast`, `hw.slice` and struct
or array ops are never removed. Pure `comb` ops are removed, so DCE behaves
differently across dialects. This is an optimization gap, not a soundness bug,
but it needs a deliberate decision per §32. `seq` and `sv` ops must stay
effectful.

**M16. Constructors and verifiers disagree** (new). Examples:
- `AddOp::new` takes a `Vec<Value>` but the op is `NOpdsInterface<2>`, while
  `SubOp::new` takes `lhs, rhs`.
- `ArrayCreateOp::new` asserts the array is non-empty, but the verifier allows
  zero elements.
- `ConstantOp::new` asserts width > 0, but the verifier does not check it.

Anything the constructor asserts and the verifier does not check can be built
through the parser.

**M17. `test_support` is compiled into the library** (new). `src/lib.rs:12`
declares `pub(crate) mod test_support;` without `#[cfg(test)]`. It imports
`crate::hw` and `crate::register_all`, which breaks the `seq`-only build (M11),
and it puts test helpers with panicking `expect`s into release builds. Gate it
with `#[cfg(test)]`.

---

## Regression tests

The `#[ignore]` ratchet is in place. `cargo test -- --ignored` lists 14 failing
tests, at least one per open finding with a runtime symptom, and plain
`cargo test` stays green. All 14 are about the lowering to `sv` and its printer,
which the flow to GDSII does not use. State of 2026-12-24.

| Finding | Test | State |
|---|---|---|
| C1 | `comb::eval_tests::fold_dispatches_comb_ops`; `comb::canonicalization::tests::{commutative_ops_move_constants_to_the_right, add_of_zero_is_its_other_operand, sub_of_a_constant_becomes_add_of_its_negation, block_driver_simplifies_and_keeps_ir_valid}`; `hw_tests::cycles::self_loop_is_rejected` (the name-based classification it guarded no longer exists) | passing |
| M12 | `comb::canonicalization::tests::single_operand_bitwise_ops_do_not_panic`, plus the swap check in `commutative_ops_move_constants_to_the_right` | passing |
| C2, C3, C4, C5, C6, C9 | `tests/soundness_tests.rs` (C4 also `lowered_memory_read_output_is_declared`) | ignored, failing |
| C7 | `comb::eval_tests::bit_structure_ops_match_reference`, `fold_concat_on_real_ir` | passing |
| C8 | `comb::eval_tests::shifts_match_reference_for_amounts_beyond_a_machine_word` | passing |
| C10 | `memory_write_ports_share_one_process` | ignored, failing |
| C11 | `declared_width_matches_assigned_value`, `assign_cannot_drive_an_input_port` | ignored, failing |
| H1 | `tests/verifier_totality.rs` (`KNOWN_PANICKING_OPS` is empty) | passing |
| H2, H3, H5, M3 | `tests/soundness_tests.rs` | passing |
| H7 | `lowering_is_idempotent` | ignored, failing |
| H6 | `hw_tests::cycles::*`: loop through `hw.wire`, `sv` expression loop, register-broken loop, async vs sync reset value, 100,000-op chain and cycle | passing |
| H8 | `data_cannot_become_a_clock_or_reset` (all six routes in one test) | passing |
| H9 | `wide_attributes_are_not_truncated`; `comb::canonicalization::tests::replicate_count_is_not_truncated` | passing |
| H10 | `printer_output_is_linear_in_ir_size` | ignored, failing |
| H11 | `failed_lowering_leaves_the_module_unchanged` | passing |
| H12 | `memory_handles_cannot_be_muxed` | passing |
| M13 | `non_integer_declarations_are_valid_sv` | ignored, failing |
| H4, M11, M17 | none | H4 needs a stack-overflow harness (a subprocess). M11 and M17 are build failures, which belong in a CI feature matrix. |

Tests without a module path are in `tests/soundness_tests.rs`. The pass 1
regression guards for C1 and H6 were missing, probably lost when the fixes were
cherry-picked. They have been restored in `comb/canonicalization.rs` and
`comb/cycles.rs`.

The clippy lints added in `5e1d307` (`unwrap_used`, `expect_used`, `panic`,
`indexing_slicing`, `arithmetic_side_effects`) are set to `warn`. The library
currently produces 180 warnings: 76 `expect`, 37 indexing, 28 arithmetic,
26 `unwrap` and 9 `panic`. Nothing fails on them, so they do not catch anything
yet. Run CI with `-D warnings` once the count is zero, or ratchet the count the
same way as `KNOWN_PANICKING_OPS`.

## Suggested fix order
1. **Test hygiene:** gate `test_support` (M17) and add a CI feature-matrix job
   (M11). The missing C1/H6 tests and the pass 2 tests are now in place.
2. **H1, H2, H3, H9:** make verification total, panic-free and free of
   truncation. Everything else relies on the verifier.
3. **H8, H12, H5:** add a type classification (data / clock / reset / storage)
   and enforce it in every op that is generic over types. This one change closes
   three findings.
4. **C7, C8:** fix the folds now that dispatch reaches them.
5. **C2–C6, C9–C11, H10, M13:** printer and lowering correctness. Use golden
   output tests, and check every golden output with a real SV front end
   (see audit 2 below).
6. **H4, H6, H7, H11:** recursion, cycles, idempotence, atomic lowering.
7. **M\***: contract work (type verifiers, module signatures, clock identity,
   memory conflict policy), as dialect design decisions per AGENTS.md.

---

## Other audits worth running

This audit covers one property: the dialects in `src/` do what their verifiers
and docs claim. Infrastructure meant to serve future HDLs needs more than that.
Roughly in priority order:

### Correctness of what is emitted
1. **Semantic-contract conformance.** For each dialect, go through the
   AGENTS.md §42 checklist op by op, and record each item as present, missing
   or intentionally omitted. This is the audit that produces findings like M4,
   M5 and M14 systematically instead of by accident.
2. **Translation validation of the SV backend.** Compile every golden and
   fuzzed output with a strict SV front end (slang, Verilator `--lint-only`,
   Verible). Then check emitted SV against the IR's reference semantics, by
   simulation (Verilator or Icarus driven from `comb::eval` plus a cycle model
   of `seq`) and by equivalence checking (Yosys `eqy`, SymbiYosys, or CIRCT's
   `circt-lec`). This would have found C2–C4, C10 and C11 automatically.
3. **Rewrite soundness.** Prove each canonicalization and fold as an SMT
   query, Alive2-style: for all inputs, is the rewritten value equal to the
   original at the given width? Do this before the rewrite set grows. H9's
   `replicate → x` rewrite is the kind of bug this catches.
4. **Lowering information-preservation audit** (§27). For every lowering,
   build a table of what it preserves, what it drops on purpose, and what it
   drops by accident: reset priority, read-during-write, clock edge, names,
   locations. C6 is the first entry.

### Hardware-specific semantics
5. **Clock-domain and reset-domain crossing (CDC/RDC).** Once clocks have
   identity (M4), audit that every crossing is either explicit and synchronized
   or rejected. Cover reset release ordering as well.
6. **4-state and X-propagation semantics.** Decide whether the IR is 2-state or
   4-state at each level. Audit every fold and canonicalization against that
   choice (§20); for example, `mul(x, 0) → 0` is invalid under X-pessimism.
   Also audit what the emitted `logic` means under 4-state simulation.
7. **Synthesizability and target legality.** Define the synthesizable subset of
   each dialect and check that the SV backend emits only that subset, for
   example no async reset with a non-constant value (M5) and no
   multiply-driven `always_ff` (C10).
8. **Hierarchy and symbol audit.** Check module and instance resolution, port
   type agreement, recursion, extern modules and parameter elaboration. This is
   M3 done properly, together with the symbol-table design it needs.

### Robustness against untrusted input
9. **Fuzzing.** Run `cargo-fuzz` against the pliron parser and then
   `verify_op` → `validate_module` → `lower_module` → `render_module`. The
   oracle is: no panic, no hang, bounded output, and verified input produces
   output that a strict SV front end accepts. This targets H1–H4, H9 and H10.
   Grammar-aware fuzzing of `v-parser` with sv-tests inputs belongs here too.
10. **Resource-exhaustion audit.** Look for exponential output (H10), recursion
    depth (H4), quadratic passes (`eval_parity` and the bit loops are O(w²)),
    and widths or counts that size allocations (`replicate` with a huge count).
    Set explicit limits and document them.
11. **Injection and identifier audit.** Check escaping and keyword handling
    for every emitted name, across every backend (C9). Do the same for any
    future backends (VHDL, FIRRTL, netlists).

### Engineering infrastructure
12. **Textual IR round-trip.** For every op and type, check that
    `parse(print(x))` equals `x` structurally, and that `verify` gives the same
    result before and after.
13. **Pass-pipeline invariants.** Every pass must preserve `verify_op`, be
    idempotent (H7), be atomic on failure (H11), and be deterministic (no
    output dependence on hash iteration order).
14. **Interface and trait audit** (§23–24). Remove every remaining
    string-dispatch site (C1). Check that each declared trait is a true
    invariant: `SideEffects` (M15), `IsTerminator` without `HasParent` (M3),
    and so on.
15. **API panic audit.** List every public function that can panic, then drive
    the clippy lints to zero and enforce them (`-D warnings`). Check that
    constructors and verifiers agree (M16).
16. **Build matrix and dependency audit.** Test the feature-flag matrix in CI
    (M11) and pin an MSRV. Run `cargo-deny` / `cargo-audit` for advisories and
    licences, and review `unsafe` in dependencies (`awint`, `memmap2`). Plan
    for upgrades of the pinned pliron version.
17. **Test-suite quality.** Measure coverage with `cargo llvm-cov` and run
    mutation testing with `cargo-mutants` on `eval`, `canonicalization` and
    the printer. Mutation testing finds tests that pass whatever the code does.
    Keep the ignored-test ratchet complete, so every finding has a test.
18. **Documentation drift.** Diff every claim in `docs/*.md` and the doc
    comments against what the code enforces. Examples: `ClockType` claims
    clock-domain identity, the union is called "tagged", and the bitcast message
    names `comb.zext`. Docs that overstate the guarantees mislead users of the
    infrastructure more than missing docs do.
19. **Debug-info and source-location preservation.** Check that every pass
    keeps `Location`s, and that errors and emitted SV point back to the
    original HDL source. HDL users need this to trust the tool.
