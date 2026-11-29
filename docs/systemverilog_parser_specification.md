# `v-parser`: current state

> **Note.** This document describes what `v-parser` does today, read from its
> source on `main`. It is not the language contract. The accepted language
> and its meaning after import are defined by
> [frontend_subset.md](frontend_subset.md). Where they disagree, that document
> wins, and this one lists the gaps (section 10).

## 1. Status

- **It does not build.** `v-parser/` is not a member of the workspace: the
  `members = ["v-parser"]` line in the root `Cargo.toml` is commented out, so
  `cargo build` inside `v-parser/` stops with "current package believes it's
  in a workspace when it's not". `pre-ci.sh` and CI never compile it.
- **Its tests are stale.** `v-parser/tests/sv_tests.rs` builds modules with
  `ModuleOp::new(ctx, name, vec![types])`. Since the module-signature change
  (M3), `ModuleOp::new` takes a `TypedHandle<ModuleType>`. Five more parser
  tests at the end of the file (selects and vector declarations) are
  commented out.
- **The binary is empty.** `v-parser/src/main.rs` has an empty `main`.
- **Everything below describes the source as written.** None of it has been
  confirmed by running the code, because the code cannot run.

The branch `bin-parser` has a redesign: a pass pipeline, a `ModulePlan`, and
a command-line driver. It is not merged, and this document does not cover it.

## 2. Entry point and structure

| File | Contents |
|---|---|
| `src/lib.rs` | `parse_sv_module(ctx, source) -> Result<ModuleOp>` |
| `src/core.rs` | `ParsedPort` and `SvModuleLowerer`, which walks the syntax tree and builds IR |
| `src/utils.rs` | `int_attr` and `parse_number_literal` |
| `src/main.rs` | empty |

`parse_sv_module`:

1. calls `sv_parser::parse_sv_str` (crate `sv-parser` 0.13.5, IEEE
   1800-2017) with no defines, no include paths and an empty file name;
2. on a syntax error, returns `sv-parser syntax error: <Debug of the error>`;
3. builds an `SvModuleLowerer` and calls `lower_module`.

It returns the `hw.module` **without verifying it**. The caller must run
`verify_op` or `validate_module`.

`sv-parser` parses the full standard. Lexing, preprocessing, precedence and
associativity come from its syntax tree, and `v-parser` has no lexer or
grammar of its own. What `v-parser` supports is decided by which syntax-tree
nodes `SvModuleLowerer` recognizes.

## 3. Output IR

The parser emits one `hw.module` with `sv` ops in its body, ending in
`hw.output`. It emits no `comb` or `seq` ops. The only `seq` items it uses
are the `!seq.clock`, `!seq.reset` and `!seq.mem` types.

| Op | Emitted for | Attributes it sets |
|---|---|---|
| `hw.module` | the first ANSI module in the source | name, port signature |
| `hw.output` | end of the module | – |
| `sv.wire_decl` | a net declaration | `wire_target` |
| `sv.logic_decl` | a data declaration not starting with `reg` | `logic_target` |
| `sv.reg_decl` | a data declaration starting with `reg` | `reg_target` |
| `sv.mem_decl` | a data declaration with an unpacked range of depth > 1 | `memory_target` |
| `sv.assign` | `assign` | `assign_target` |
| `sv.always_comb` | `always_comb` | `comb_target` |
| `sv.always_ff_no_reset` | `always_ff` with no `if` | `ff_nr_target` |
| `sv.always_ff` | `always_ff` with an `if` / `else` | `ff_target`, `ff_async_reset`, `ff_reset_polarity` |
| `sv.instance` | each instance in a module instantiation | `sv_instance_name`, `sv_instance_module` |
| `sv.binary_expr` | a binary operator | `binary_operator` |
| `sv.unary_expr` | a unary operator | `unary_operator` |
| `sv.mux_expr` | `?:` | – |
| `sv.concat_expr` | `{a, b, …}` | – |
| `sv.slice_expr` | `a[msb:lsb]` with literal bounds | `slice_low_bit`, `slice_width` |
| `sv.index_expr` | `a[expr]` | – |
| `sv.constant` (`ConstantExprOp`) | a number literal; a missing output | `constant_value`, `constant_width` |

`sv.case`, `sv.bpa`, `sv.nba`, `sv.mem_read` and `sv.mem_write` exist in
`src/sv/ops.rs`, but the parser never emits them.

`sv.always_comb`, `sv.always_ff` and `sv.always_ff_no_reset` have **no
result**. The value a process assigns is never visible to the rest of the
module (see section 6).

## 4. Module header and ports

- **Module.** `lower_module` takes the first `ModuleDeclarationAnsi` in the
  tree. Any other modules in the source are ignored. If the first module
  found is non-ANSI, it fails with `non-ANSI module declarations are not yet
  supported`.
- **Parameters.** The `#(…)` parameter port list is not read. A parameter
  used in a range evaluates as described under "Widths".
- **Direction.** `input`, `output` and `inout` are read. A port with no
  direction inherits the previous port's direction, and the first port
  defaults to `input`. `ref` is rejected (`ref ports are not supported in
  RTL`). An `inout` port is treated as both an input and an output, so it
  appears in both lists of the signature.
- **Widths.** Width comes from the first `[msb:lsb]` range in the port
  declaration. Each bound's *text* goes through `parse_number_literal`, so
  only literal bounds work. Width is `|msb - lsb| + 1`, or 1 with no range.
- **Clock and reset classification is by name.** An input named exactly
  `clk` or `clock` with width 1 gets type `!seq.clock`. An input named `rst`
  or `reset` with width 1 gets `!seq.reset`. Every other input, including
  `rst_n`, is a signless `iN`. Outputs are always `iN`.
- **Signature.** `ModuleType::from_ports` is called with the inputs and the
  outputs, in declaration order. Input block arguments are named after their
  ports and bound in the scope.

## 5. Declarations

Each module item is classified by **searching its whole subtree**
(`unwrap_node!`) for the following nodes, in this order. The first match
wins:

1. `ContinuousAssign` → section 6;
2. `NetDeclaration` → `sv.wire_decl`;
3. `DataDeclaration` → `sv.logic_decl`, `sv.reg_decl` or `sv.mem_decl`;
4. `AlwaysConstruct` → section 6;
5. `ModuleInstantiation` → section 7;
6. otherwise: `unsupported SystemVerilog construct: unsupported module item`.

For declarations:

- Only the **first** identifier is declared (`wire a, b;` declares `a`).
- Width is taken as for ports.
- `reg` versus `logic` is decided by whether the declaration's text starts
  with `reg`.
- An unpacked dimension with a literal range (`[0:15]`) of depth > 1 makes a
  `!seq.mem<depth x iW>` and `sv.mem_decl`. A size-only dimension (`[16]`,
  `[DEPTH]`) has no range, so its depth is 1 and the array becomes a scalar
  declaration.
- The declared name is bound in the scope to the declaration's result.

## 6. Assignments and processes

### Continuous assignment

`assign lhs = rhs;` lowers `rhs`, emits `sv.assign` with `assign_target` set
to the *text* of `lhs`, and rebinds that text in the scope to the result.
Reads after the `assign` see the new value. Reads before it see the
declaration. The target does not have to be declared. An `lhs` that is a
select or a concatenation is stored as its full text, for example
`"q[3:0]"`.

### Scope and outputs

The scope is one map from name to value, filled in source order. A name used
before the line that declares or assigns it is an error: `unresolved
identifier '<name>'`.

At the end of the module, each output port takes the value bound to its name.
That binding exists only if an `assign` or a declaration used that name. If
not, the output is driven by the constant 0, with no error.

### `always_comb`

`lower_always_comb` finds the **first** assignment anywhere in the statement
(`NonblockingAssignment`, `OperatorAssignment` or `VariableAssignment`). It
lowers that assignment's right-hand side and emits one `sv.always_comb`.
Every other statement in the block is ignored. Conditions are ignored as
well: `if (s) y = a; else y = b;` becomes `y = a`.

### `always_ff`

1. The statement must contain a `ProceduralTimingControlStatement`.
   Otherwise the error is `always_ff requires timing control`.
2. The event-control text is split on the substring `"or"`. In each piece,
   the last word is taken as the signal name. The first piece's name is the
   clock. A second piece's name is an asynchronous reset: `negedge` gives
   `active_low`, and anything else gives `active_high`. `posedge` and
   `negedge` are not otherwise checked. The clock edge is not recorded.
3. If the statement contains **no** `ConditionalStatement`, the first
   assignment in it gives `sv.always_ff_no_reset(clock, next)`.
4. If it contains one, the **first** `if` found is the reset:
   - with an event-list reset, `ff_async_reset = true`, and the polarity
     comes from the edge;
   - otherwise the code is meant to treat the `if` as a synchronous reset,
     named after the condition's text, with a leading `!` or `~` giving
     `active_low`. That branch cannot run: it matches the result of
     `unwrap_node!(…, CondPredicate)` against `RefNode::ConditionalStatement`,
     which never matches. So **every** `if` in an `always_ff` that has no
     event-list reset fails with `cannot extract reset condition`;
   - the first assignment in the `then` branch gives the reset value, and
     the first assignment in the `else` branch gives the next value. Both
     must have the same target text (`reset target '…' does not match
     next-state target '…'`). A missing `else` is an error;
   - the result is `sv.always_ff(clock, next, reset, reset_value)`.

### Other processes

`always`, `always @*` and `always_latch` give `unsupported SystemVerilog
construct: unsupported always construct type`. An `initial` block matches no
recognized node and gives the "unsupported module item" error.

## 7. Instances

For each instance in a `ModuleInstantiation`:

- `sv_instance_module` is the module name's text, and `sv_instance_name` is
  the instance name. The module is not looked up, and it does not have to
  exist.
- The operands are the connected values **in the order they are written**.
  Ordered connections `(a, b)` take the expression. Named connections
  `.p(e)` take `e`, and the port name `p` is ignored. Implicit connections
  `.p` look up `p` in the parent scope. Empty connections `()` and `.p()`
  add no operand. Wildcard connections `.*` are skipped.
- Parameter overrides `#(…)` are not read.
- Instance outputs are not bound to anything.

## 8. Expressions

`lower_expression` searches the expression's subtree and lowers the first
kind of node it finds, in this order:

| Order | Syntax-tree node | Lowering | Result type |
|---|---|---|---|
| 1 | `ExpressionBinary`, `ConstantExpressionBinary` | `sv.binary_expr` with the operator text | the type of the **left** operand |
| 2 | `ExpressionUnary`, `ConstantExpressionUnary` | `sv.unary_expr` with the operator text | the operand's type |
| 3 | `ConditionalExpression`, `ConstantExpressionTernary` | `sv.mux_expr(cond, a, b)` | the type of `a` |
| 4 | `Concatenation`, `ConstantConcatenation` | `sv.concat_expr` | sum of operand widths (a non-integer counts as 1) |
| 5 | `Primary`, `ConstantPrimary` | below | |
| 6 | `Number`, `IntegralNumber` | `sv.constant` | width from the literal |
| 7 | `SimpleIdentifier`, `EscapedIdentifier` | scope lookup | the bound value's type |

Otherwise the error is `unsupported SystemVerilog expression: unsupported
expression`.

Primaries:

- `( e )` lowers `e`.
- An identifier with a select:
  - `a[msb:lsb]` with literal bounds gives `sv.slice_expr` with
    `slice_low_bit = min` and `slice_width = |msb - lsb| + 1`;
  - otherwise, if the select contains any expression, it gives
    `sv.index_expr(a, e)` with an `i1` result;
  - otherwise it is the plain identifier.
- Number literals are lowered by `parse_number_literal` (below).

The `sv` verifiers accept these operators. `sv.binary_expr` accepts `+ - * /
% << >> >>> & | ^ ~^ ^~ == != < <= > >= && ||`. `sv.unary_expr` accepts `~ !
- & | ^ ~& ~| ~^ ^~`. The parser passes the operator text through
unchanged, so any other operator (for example `<<<`, `===` or `**`) is only
rejected when the module is verified.

No widths are reconciled. Operands of different widths are not extended,
comparisons do not produce `i1`, the condition of `?:` is not reduced to one
bit, and signedness (`signed`, `$signed`) is not tracked.

### Number literals (`parse_number_literal`)

- `W'<base><digits>`: the width is `W`, or 32 if `W` is empty or does not
  parse. The base is hexadecimal if the text after `'` contains `h`/`H`,
  else binary if it contains `b`/`B`, else octal if it contains `o`/`O`, else
  decimal. A leading `s`/`S` is removed. `_` is removed.
- No `'`: decimal, width 32.
- The value is a `u64`. If the digits do not parse (because of `x`, `z`, `?`,
  more than 64 bits, or a non-literal such as `WIDTH-1`), the value is
  **0**, with no error.
- `'0` and `'1` become a 32-bit 0 and a 32-bit 1.
- The value is not checked against the width.

## 9. Diagnostics

- Every error is `verify_err!` with `Location::Unknown`, because
  `locate_to_loc` is a stub. No error says where in the source it happened.
- Lowering stops at the first error.
- Messages the code can produce: `sv-parser syntax error: …`, `no supported
  SystemVerilog module declaration found in syntax tree`, `non-ANSI module
  declarations are not yet supported`, `ref ports are not supported in RTL`,
  `port missing identifier`, `invalid module identifier '…'`,
  `unsupported SystemVerilog construct: unsupported module item`,
  `unsupported SystemVerilog construct: unsupported always construct type`,
  `unsupported SystemVerilog expression: unsupported expression` (and
  `… primary expression`), `unresolved identifier '…'`, `always_ff requires
  timing control`, `cannot extract clock from sensitivity list`, `cannot
  extract reset condition`, `cannot find assignment inside procedural block`,
  `reset target '…' does not match next-state target '…'`, `conditional
  statement missing else branch`, `concatenation cannot be empty`, and a few
  internal "invalid …" / "expected …" messages for unexpected node shapes.

## 10. Silent wrong results

These inputs give IR without any error, and the IR does not mean what the
source means. Each one breaks a rule in
[frontend_subset.md](frontend_subset.md). They are the first things to fix,
or to turn into errors, when `v-parser` is revived (issue 002).

| Input | What happens | Contract rule |
|---|---|---|
| `logic [WIDTH-1:0] x;` | the bound `WIDTH-1` parses as 0, so `x` has width 1 | Parameters, Widths |
| `logic [7:0] m [16];` | the depth has no range, so `m` becomes a scalar | Memories and arrays |
| a second module in the file | ignored | Hierarchy |
| a block with several statements in `always_comb` / `always_ff` | only the first assignment is kept | Combinational and sequential processes |
| `always_comb if (s) y = a; else y = b;` | `y = a` | Combinational processes |
| `always_ff @(posedge clk or negedge rst_n) if (!rst_n) q <= 0; else if (en) q <= d;` | the next value is `d`; the enable is dropped | Sequential processes |
| `always_ff @(posedge clk or posedge rst) if (!rst) …` | polarity comes from the edge only; the `!` in the test is not checked | Resets (FE406) |
| an output driven by `always_ff`, `always_comb` or an instance | the output is the constant 0 | Drivers |
| `wire a, b;` | only `a` is declared | Types |
| `wire w = e;` | `w` is declared, and `= e` is dropped | Drivers |
| `@(posedge clk, negedge rst_n)` (comma form) | one piece, so the "clock" is `rst_n` | Clocks |
| a clock or reset name containing `or` (`clk_core`) | the event text is split inside the name | Clocks |
| an asynchronous reset named `rst_n` | typed `i1`, not `!seq.reset`; the module fails verification | Resets |
| `a == b` on 8-bit values | result type `i8`, not `i1` | Widths and signedness |
| `a + b` with `a: i4`, `b: i8` | no extension; result type `i4` | Widths and signedness |
| `m[i]` with `m` a memory or a vector element of width > 1 | `sv.index_expr` with an `i1` result | Selects, Memories |
| `v[b +: 4]` | lowered as the bit-select `v[b]` | Selects |
| `8'hx`, `'x`, a literal wider than 64 bits | the value 0, no `x_assumed`, no error | 4-state policy, FE702 |
| `4'h1F` | the value 31 in a 4-bit attribute | FE702 |
| `child u(.b(y), .a(x));` | operands `(y, x)`; port names are ignored | Hierarchy |
| `generate … assign … endgenerate` | matches `ContinuousAssign` inside it, lowered once | Parameters (generate) |
| `typedef enum … state_t;` | a `DataDeclaration`, misread as a variable declaration | Types |
| `#(.W(16))` parameter overrides | ignored | Parameters |

## 11. Tests

`v-parser/tests/sv_tests.rs` mostly tests the `sv` dialect: op verifiers,
lowering, canonicalization and the printer, all on hand-built IR. Two tests
call `parse_sv_module`:

- `test_sv_parser_combinational_module`: two `assign`s through a `wire`;
- `test_sv_parser_sequential_module_roundtrip`: one `always_ff
  @(posedge clk)` with a single nonblocking assignment.

Five more parser tests are commented out. There are no rejection tests and no
tests on the reference corpus. With the stale `ModuleOp::new` calls the file
does not compile (section 1).

## 12. Distance from the contract

Against [frontend_subset.md](frontend_subset.md), the main missing pieces
are:

- a build in the workspace, and tests that run in CI;
- parameter and generate elaboration;
- IEEE 1800 width and signedness rules;
- full process lowering: every statement, `if` / `case` as mux trees,
  latch checks, and resets found from event controls and declared resets
  instead of names;
- several modules and resolved hierarchy;
- arbitrary-width literals and the 4-state policy;
- real source locations, the `FE` codes, and reporting every error.

None of R1–R5 can be imported correctly today. For example, R1's `count`
port is `[WIDTH-1:0]`, which becomes 1 bit, and its `always_ff` (a
synchronous reset with an `if`) fails with `cannot extract reset condition`.
R2's `always_comb` `unique case` lowers to only its first arm,
`next = a + b`. Issue 002 decides
whether to fix `v-parser` (possibly from the `bin-parser` design) or to use
slang.
