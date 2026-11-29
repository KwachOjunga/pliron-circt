//! Soundness regression tests for the public lowering, printing, validation
//! and verification APIs.
//!
//! NOTE: Each test asserts the *correct* behaviour. Tests for bugs that are still
//! open are `#[ignore]`d with the finding ID from `docs/soundness_audit.md`,
//! so plain `cargo test` stays green while `cargo test -- --ignored` lists
//! every open soundness bug. When a bug is fixed, delete its `#[ignore]` line
//! and the test becomes a permanent regression guard.

use pliron_circt::hw::ModuleType;
use std::panic::{AssertUnwindSafe, catch_unwind};

use pliron::common_traits::Verify;

use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::{Op, verify_op},
    operation::Operation,
    r#type::TypeHandle,
    utils::apint::APInt,
    value::Value,
};
use pliron_circt::{
    comb::{ExtractOp, MuxOp, ReplicateOp},
    hw::{
        self, BitcastOp, ConstantOp, ModuleOp, OutputOp, SliceOp, StructField, UnionCreateOp,
        UnionExtractOp, UnionType,
    },
    register_all,
    seq::{ClockType, CompRegOp, HLMemOp, HLMemReadOp, HLMemWriteOp, MemoryType, ResetType},
    sv::{self, AlwaysCombOp, AssignOp, BinaryExprOp, CaseOp, WireDeclOp},
};

// -----------------------------------------------------------------------------
// Helpers
// -----------------------------------------------------------------------------

fn context() -> Context {
    let mut ctx = Context::new();
    register_all(&mut ctx);
    ctx
}

fn int(ctx: &Context, width: u32) -> TypeHandle {
    IntegerType::get(ctx, width, Signedness::Signless).into()
}

fn clock(ctx: &Context) -> TypeHandle {
    ClockType::get(ctx).into()
}

/// A module with named inputs: `ports` is `[(name, type)]`.
fn module(
    ctx: &mut Context,
    name: &str,
    ports: &[(&str, TypeHandle)],
) -> (ModuleOp, Ptr<BasicBlock>, Vec<Value>) {
    let signature = ModuleType::from_ports(ctx, ports, &[]).unwrap();
    let module = ModuleOp::new(ctx, name.try_into().unwrap(), signature);
    let body = module.get_body(ctx);
    let args = (0..ports.len())
        .map(|i| body.deref(ctx).get_argument(i))
        .collect();
    (module, body, args)
}

fn append(ctx: &Context, body: Ptr<BasicBlock>, op: &impl Op) {
    op.get_operation().insert_at_back(body, ctx);
}

fn finish(ctx: &mut Context, body: Ptr<BasicBlock>, outputs: Vec<Value>) {
    let out = OutputOp::new(ctx, outputs);
    append(ctx, body, &out);
    let parent = body.deref(ctx).get_parent_op(ctx).unwrap();
    let module = Operation::get_op::<ModuleOp>(parent, ctx).unwrap();
    module.declare_numbered_outputs(ctx).unwrap();
}

fn render(ctx: &Context, module: &ModuleOp) -> String {
    sv::printer::render_module(ctx, module).expect("render succeeds")
}

fn op_count(ctx: &Context, module: &ModuleOp) -> usize {
    module.get_body(ctx).deref(ctx).iter(ctx).count()
}

fn i64_attr(ctx: &Context, value: u64) -> IntegerAttr {
    let ty = IntegerType::get(ctx, 64, Signedness::Signless);
    IntegerAttr::new(
        ty,
        APInt::from_u64(value, core::num::NonZero::new(64).unwrap()),
    )
}

/// Run `f`, turning a panic into `Err("panicked: ...")`.
fn no_panic<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|payload| {
        let msg = payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default();
        format!("panicked: {msg}")
    })
}

/// `y = (a + b) * c`, assigned to `y` and driven to the module output.
fn arithmetic_module(ctx: &mut Context) -> ModuleOp {
    let i8t = int(ctx, 8);
    let (m, body, args) = module(ctx, "top", &[("a", i8t), ("b", i8t), ("c", i8t)]);
    let add = BinaryExprOp::new(ctx, "+", args[0], args[1], i8t);
    append(ctx, body, &add);
    let sum = add.result(ctx);
    let mul = BinaryExprOp::new(ctx, "*", sum, args[2], i8t);
    append(ctx, body, &mul);
    let product = mul.result(ctx);
    let assign = AssignOp::new(ctx, "y", product);
    append(ctx, body, &assign);
    let y = assign.result(ctx);
    finish(ctx, body, vec![y]);
    m
}

/// `q = reg(d)` on `clk`, with an unnamed register result.
fn register_module(ctx: &mut Context) -> ModuleOp {
    let (i8t, clk) = (int(ctx, 8), clock(ctx));
    let (m, body, args) = module(ctx, "top", &[("clk", clk), ("d", i8t)]);
    let reg = CompRegOp::new(ctx, args[0], args[1], i8t);
    append(ctx, body, &reg);
    let state = reg.result(ctx);
    let assign = AssignOp::new(ctx, "q", state);
    append(ctx, body, &assign);
    let q = assign.result(ctx);
    finish(ctx, body, vec![q]);
    m
}

// -----------------------------------------------------------------------------
// SV printer and lowering
// -----------------------------------------------------------------------------

#[test]
fn printer_emits_inputs_and_continuous_assign() {
    let mut ctx = context();
    let m = arithmetic_module(&mut ctx);
    let text = render(&ctx, &m);
    assert!(text.starts_with("module top ("), "{text}");
    for port in [
        "input logic [7:0] a",
        "input logic [7:0] b",
        "input logic [7:0] c",
    ] {
        assert!(text.contains(port), "missing `{port}` in:\n{text}");
    }
    assert!(text.contains("assign y = "), "{text}");
    assert!(text.trim_end().ends_with("endmodule"), "{text}");
}

#[test]
#[ignore = "known bug C2 (docs/soundness_audit.md): hw.output is ignored, so modules are emitted without output ports"]
fn printer_emits_output_ports() {
    let mut ctx = context();
    let m = arithmetic_module(&mut ctx);
    let text = render(&ctx, &m);
    assert!(text.contains("output"), "no output port in:\n{text}");
}

#[test]
#[ignore = "known bug C3 (docs/soundness_audit.md): nested expressions are emitted without parentheses"]
fn printer_preserves_operator_precedence() {
    let mut ctx = context();
    let m = arithmetic_module(&mut ctx);
    let text = render(&ctx, &m);
    assert!(
        !text.contains("a + b * c"),
        "(a + b) * c emitted as a + b * c:\n{text}"
    );
    assert!(text.contains("(a + b)"), "{text}");
}

#[test]
#[ignore = "known bug C4 (docs/soundness_audit.md): register targets and their uses get different names"]
fn lowered_register_output_is_the_name_its_users_reference() {
    let mut ctx = context();
    let m = register_module(&mut ctx);
    sv::lowering::lower_module(&mut ctx, &m).unwrap();
    let text = render(&ctx, &m);
    let used = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("assign q = ")?.strip_suffix(';'))
        .unwrap_or_else(|| panic!("no `assign q` in:\n{text}"));
    let driven = text
        .lines()
        .find_map(|l| l.trim().strip_suffix(" <= d;"))
        .unwrap_or_else(|| panic!("no register update in:\n{text}"));
    assert_eq!(
        used, driven,
        "q reads `{used}` but the register drives `{driven}`:\n{text}"
    );
}

#[test]
#[ignore = "known bug C5 (docs/soundness_audit.md): the printer silently drops unlowered seq ops"]
fn printer_refuses_unlowered_state() {
    let mut ctx = context();
    let m = register_module(&mut ctx);
    match sv::printer::render_module(&ctx, &m) {
        Err(_) => {}
        Ok(text) => assert!(text.contains("always_ff"), "register vanished:\n{text}"),
    }
}

#[test]
#[ignore = "known bug C5 (docs/soundness_audit.md): the printer silently drops sv.case"]
fn printer_does_not_drop_case() {
    let mut ctx = context();
    let i8t = int(&ctx, 8);
    let (m, body, args) = module(&mut ctx, "top", &[("sel", i8t)]);
    let case = CaseOp::new(&mut ctx, "out", args[0]);
    append(&ctx, body, &case);
    finish(&mut ctx, body, vec![]);
    match sv::printer::render_module(&ctx, &m) {
        Err(_) => {}
        Ok(text) => assert!(text.contains("case"), "sv.case vanished:\n{text}"),
    }
}

#[test]
#[ignore = "known bug C6 (docs/soundness_audit.md): read-during-write policy is dropped in lowering; write-first is emitted as read-first"]
fn write_first_memory_is_not_emitted_as_read_first() {
    let mut ctx = context();
    let (i8t, i4t, i1t, clk) = (int(&ctx, 8), int(&ctx, 4), int(&ctx, 1), clock(&ctx));
    let (m, body, args) = module(
        &mut ctx,
        "top",
        &[("clk", clk), ("addr", i4t), ("wdata", i8t), ("we", i1t)],
    );
    let mem_ty: TypeHandle = MemoryType::get(&ctx, 16, i8t).into();
    let mem = HLMemOp::new(&mut ctx, mem_ty, "write-first");
    append(&ctx, body, &mem);
    let memory = mem.result(&ctx);
    let write = HLMemWriteOp::new(&mut ctx, args[0], memory, args[1], args[2], args[3]);
    append(&ctx, body, &write);
    let read = HLMemReadOp::new(&mut ctx, args[0], memory, args[1], i8t);
    append(&ctx, body, &read);
    let data = read.result(&ctx);
    finish(&mut ctx, body, vec![data]);

    // Acceptable outcomes: lowering refuses the policy, or the emitted read
    // forwards the write. Unacceptable: a plain registered (read-first) read.
    let Ok(_) = sv::lowering::lower_module(&mut ctx, &m) else {
        return;
    };
    let text = render(&ctx, &m);
    let plain_read = text.lines().any(|l| {
        let l = l.trim();
        l.ends_with("<= memory_0[addr];") && !l.contains('?')
    });
    assert!(
        !plain_read,
        "write-first memory emitted with read-first semantics:\n{text}"
    );
}

#[test]
#[ignore = "known bug C9 (docs/soundness_audit.md): target names are emitted verbatim, allowing SystemVerilog injection"]
fn names_cannot_inject_systemverilog() {
    let mut ctx = context();
    let i8t = int(&ctx, 8);
    let (m, body, args) = module(&mut ctx, "top", &[("a", i8t)]);
    let assign = AssignOp::new(&mut ctx, "y = 0; initial $finish; wire z", args[0]);
    append(&ctx, body, &assign);
    finish(&mut ctx, body, vec![]);
    if hw::validate_module(&ctx, &m).is_err() {
        return; // rejected: good
    }
    let text = render(&ctx, &m);
    assert!(
        !text.contains("initial $finish"),
        "injected statement emitted:\n{text}"
    );
}

#[test]
#[ignore = "known bug H7 (docs/soundness_audit.md): lowering leaves the seq ops in place, so a second run duplicates every process"]
fn lowering_is_idempotent() {
    let mut ctx = context();
    let m = register_module(&mut ctx);
    sv::lowering::lower_module(&mut ctx, &m).unwrap();
    let once = op_count(&ctx, &m);
    if sv::lowering::lower_module(&mut ctx, &m).is_ok() {
        assert_eq!(op_count(&ctx, &m), once, "second lowering added ops");
    }
}

// -----------------------------------------------------------------------------
// Validation and verification
// -----------------------------------------------------------------------------

#[test]
fn validate_rejects_duplicate_targets() {
    let mut ctx = context();
    let i8t = int(&ctx, 8);
    let (m, body, args) = module(&mut ctx, "top", &[("a", i8t)]);
    for _ in 0..2 {
        let assign = AssignOp::new(&mut ctx, "y", args[0]);
        append(&ctx, body, &assign);
    }
    finish(&mut ctx, body, vec![]);
    assert!(hw::validate_module(&ctx, &m).is_err());
}

#[test]
fn validate_module_reports_malformed_ops_without_panicking() {
    let mut ctx = context();
    let i8t = int(&ctx, 8);
    let (m, body, args) = module(&mut ctx, "top", &[("a", i8t)]);
    let bare = Operation::new(
        &mut ctx,
        AssignOp::get_concrete_op_info(),
        vec![i8t],
        vec![args[0]],
        vec![],
        0,
    );
    bare.insert_at_back(body, &ctx);
    finish(&mut ctx, body, vec![]);
    let result = no_panic(|| hw::validate_module(&ctx, &m).is_err());
    assert_eq!(result, Ok(true));
}

#[test]
fn validate_modules_rejects_duplicate_symbols() {
    let mut ctx = context();
    let (first, body1, _) = module(&mut ctx, "top", &[]);
    finish(&mut ctx, body1, vec![]);
    let (second, body2, _) = module(&mut ctx, "top", &[]);
    finish(&mut ctx, body2, vec![]);
    assert!(hw::validate_modules(&ctx, &[first, second]).is_err());
}

#[test]
fn clock_cannot_be_bitcast_to_data() {
    let mut ctx = context();
    let (i1t, clk) = (int(&ctx, 1), clock(&ctx));
    let (_m, body, args) = module(&mut ctx, "top", &[("clk", clk)]);
    let cast = BitcastOp::new(&mut ctx, args[0], i1t);
    append(&ctx, body, &cast);
    assert!(verify_op(&cast, &ctx).is_err());
}

#[test]
fn width_arithmetic_overflow_is_rejected() {
    let mut ctx = context();
    let (i1t, i2t) = (int(&ctx, 1), int(&ctx, 2));
    let (_m, body, args) = module(&mut ctx, "top", &[("x", i2t)]);
    // 2 bits * (2^63 + 1) wraps to 2 bits.
    let count = i64_attr(&ctx, (1 << 63) + 1);
    let rep = ReplicateOp::new(&mut ctx, args[0], count, i2t);
    append(&ctx, body, &rep);
    assert_eq!(
        no_panic(|| verify_op(&rep, &ctx).is_err()),
        Ok(true),
        "comb.replicate"
    );
    // u64::MAX + 1 wraps to 0.
    let low = i64_attr(&ctx, u64::MAX);
    let ext = ExtractOp::new(&mut ctx, args[0], low, i1t);
    append(&ctx, body, &ext);
    assert_eq!(
        no_panic(|| verify_op(&ext, &ctx).is_err()),
        Ok(true),
        "comb.extract"
    );
}

// -----------------------------------------------------------------------------
// Pass 2 findings (docs/soundness_audit.md, 2026-11-27)
// -----------------------------------------------------------------------------

fn attr(ctx: &Context, width: u32, value: u128) -> IntegerAttr {
    let ty = IntegerType::get(ctx, width, Signedness::Signless);
    IntegerAttr::new(
        ty,
        APInt::from_u128(value, core::num::NonZero::new(width as usize).unwrap()),
    )
}

fn reset(ctx: &Context) -> TypeHandle {
    ResetType::get(ctx).into()
}

fn mem(ctx: &Context, depth: u64, elem: TypeHandle) -> TypeHandle {
    MemoryType::get(ctx, depth, elem).into()
}

/// True when `name` is declared in `text`, as a port or a module-level signal.
fn is_declared(text: &str, name: &str) -> bool {
    text.lines().any(|l| {
        let l = l.trim().trim_end_matches([',', ';']);
        (l.starts_with("input ")
            || l.starts_with("output ")
            || l.starts_with("logic")
            || l.starts_with("wire")
            || l.starts_with("reg"))
            && l.split_whitespace().last() == Some(name)
    })
}

/// A memory with two write ports and one read port driving `q`.
fn two_writer_memory_module(ctx: &mut Context) -> ModuleOp {
    let (i1t, i4t, i8t, clk) = (int(ctx, 1), int(ctx, 4), int(ctx, 8), clock(ctx));
    let (m, body, a) = module(
        ctx,
        "top",
        &[
            ("clk", clk),
            ("a0", i4t),
            ("a1", i4t),
            ("d", i8t),
            ("we", i1t),
        ],
    );
    let memory = HLMemOp::new(ctx, mem(ctx, 16, i8t), "undefined");
    append(ctx, body, &memory);
    let handle = memory.result(ctx);
    for addr in [a[1], a[2]] {
        let write = HLMemWriteOp::new(ctx, a[0], handle, addr, a[3], a[4]);
        append(ctx, body, &write);
    }
    let read = HLMemReadOp::new(ctx, a[0], handle, a[1], i8t);
    append(ctx, body, &read);
    let data = read.result(ctx);
    let assign = AssignOp::new(ctx, "q", data);
    append(ctx, body, &assign);
    let q = assign.result(ctx);
    finish(ctx, body, vec![q]);
    m
}

#[test]
#[ignore = "known bug C4 (docs/soundness_audit.md): lowered memory read results are referenced by a name that is never declared"]
fn lowered_memory_read_output_is_declared() {
    let mut ctx = context();
    let m = two_writer_memory_module(&mut ctx);
    sv::lowering::lower_module(&mut ctx, &m).unwrap();
    let text = render(&ctx, &m);
    let used = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("assign q = ")?.strip_suffix(';'))
        .unwrap_or_else(|| panic!("no `assign q` in:\n{text}"));
    assert!(
        is_declared(&text, used),
        "q reads `{used}`, which is never declared:\n{text}"
    );
}

#[test]
#[ignore = "known bug C10 (docs/soundness_audit.md): each memory write port becomes its own always_ff, so the memory is multiply driven"]
fn memory_write_ports_share_one_process() {
    let mut ctx = context();
    let m = two_writer_memory_module(&mut ctx);
    if sv::lowering::lower_module(&mut ctx, &m).is_err() {
        return; // refusing multiple write ports is acceptable
    }
    let text = render(&ctx, &m);
    let writers = text
        .split("always_ff")
        .skip(1)
        .filter(|process| process.contains("memory_0[") && process.contains("] <="))
        .count();
    assert!(
        writers <= 1,
        "memory_0 is written from {writers} always_ff processes:\n{text}"
    );
}

#[test]
#[ignore = "known bug C11 (docs/soundness_audit.md): declarations are merged by name, so a wider value is assigned to a narrower declaration"]
fn declared_width_matches_assigned_value() {
    let mut ctx = context();
    let (i8t, i16t) = (int(&ctx, 8), int(&ctx, 16));
    let (m, body, a) = module(&mut ctx, "top", &[("a", i16t)]);
    let decl = WireDeclOp::new(&mut ctx, "x", i8t);
    append(&ctx, body, &decl);
    let assign = AssignOp::new(&mut ctx, "x", a[0]);
    append(&ctx, body, &assign);
    finish(&mut ctx, body, vec![]);
    if hw::validate_module(&ctx, &m).is_err() {
        return;
    }
    let Ok(text) = sv::printer::render_module(&ctx, &m) else {
        return;
    };
    assert!(
        !(text.contains("wire [7:0] x;") && text.contains("assign x = a;")),
        "16-bit value assigned to an 8-bit declaration:\n{text}"
    );
}

#[test]
#[ignore = "known bug C11 (docs/soundness_audit.md): an sv.assign target may be an input port name"]
fn assign_cannot_drive_an_input_port() {
    let mut ctx = context();
    let i8t = int(&ctx, 8);
    let (m, body, a) = module(&mut ctx, "top", &[("a", i8t)]);
    let assign = AssignOp::new(&mut ctx, "a", a[0]);
    append(&ctx, body, &assign);
    finish(&mut ctx, body, vec![]);
    if hw::validate_module(&ctx, &m).is_err() {
        return;
    }
    let Ok(text) = sv::printer::render_module(&ctx, &m) else {
        return;
    };
    assert!(!text.contains("assign a ="), "input port driven:\n{text}");
}

#[test]
fn data_cannot_become_a_clock_or_reset() {
    let mut ctx = context();
    let (i1t, i8t, clk, rst) = (int(&ctx, 1), int(&ctx, 8), clock(&ctx), reset(&ctx));
    let (_m, body, a) = module(&mut ctx, "top", &[("x", i1t), ("y", i8t), ("clk", clk)]);
    let mut accepted = Vec::new();
    let mut check = |ctx: &Context, label: &str, op: Ptr<Operation>| {
        op.insert_at_back(body, ctx);
        if no_panic(|| op.deref(ctx).verify(ctx).is_ok()) == Ok(true) {
            accepted.push(label.to_string());
        }
    };

    let constant = Operation::new(
        &mut ctx,
        ConstantOp::get_concrete_op_info(),
        vec![clk],
        vec![],
        vec![],
        0,
    );
    let one = attr(&ctx, 1, 1);
    Operation::get_op::<ConstantOp>(constant, &ctx)
        .unwrap()
        .set_attr_value(&ctx, one);
    check(&ctx, "hw.constant : !seq.clock", constant);

    let to_clock = BitcastOp::new(&mut ctx, a[0], clk);
    check(
        &ctx,
        "hw.bitcast i1 -> !seq.clock",
        to_clock.get_operation(),
    );
    let to_reset = BitcastOp::new(&mut ctx, a[0], rst);
    check(
        &ctx,
        "hw.bitcast i1 -> !seq.reset",
        to_reset.get_operation(),
    );

    let low = attr(&ctx, 64, 3);
    let slice = SliceOp::new(&mut ctx, a[1], low, clk);
    check(&ctx, "hw.slice i8 -> !seq.clock", slice.get_operation());

    let union_ty: TypeHandle = UnionType::get(
        &ctx,
        vec![
            StructField::new("c".try_into().unwrap(), clk),
            StructField::new("d".try_into().unwrap(), i1t),
        ],
    )
    .into();
    let create = UnionCreateOp::new(&mut ctx, a[2], "c".to_string().into(), union_ty);
    let packed = create.result(&ctx);
    append(&ctx, body, &create);
    let extract = UnionExtractOp::new(&mut ctx, packed, "d".to_string().into(), i1t);
    check(
        &ctx,
        "hw.union clock read back as i1",
        extract.get_operation(),
    );

    let reg = CompRegOp::new(&mut ctx, a[2], a[2], clk);
    check(&ctx, "seq.compreg of !seq.clock", reg.get_operation());

    assert!(
        accepted.is_empty(),
        "accepted by the verifier: {accepted:?}"
    );
}

/// A signed (`si64`) integer attribute holding `value`.
fn signed_attr(ctx: &Context, value: i64) -> IntegerAttr {
    let ty = IntegerType::get(ctx, 64, Signedness::Signed);
    IntegerAttr::new(
        ty,
        APInt::from_i64(value, core::num::NonZero::new(64).unwrap()),
    )
}

/// H9: a negative signed attribute must be rejected as negative, not read
/// as a huge unsigned number (`-1 : si64` as `u64::MAX`). A non-negative
/// signed attribute is an ordinary value.
#[test]
fn signed_attributes_are_read_by_value() {
    let mut ctx = context();
    let (i1t, i8t) = (int(&ctx, 1), int(&ctx, 8));
    let (_m, body, a) = module(&mut ctx, "top", &[("x", i8t)]);

    let minus_one = signed_attr(&ctx, -1);
    let ext = ExtractOp::new(&mut ctx, a[0], minus_one, i1t);
    append(&ctx, body, &ext);
    let err = verify_op(&ext, &ctx).unwrap_err().to_string();
    assert!(err.contains("non-negative"), "{err}");

    let two = signed_attr(&ctx, 2);
    let ext = ExtractOp::new(&mut ctx, a[0], two, i1t);
    append(&ctx, body, &ext);
    verify_op(&ext, &ctx).unwrap();
}

#[test]
fn wide_attributes_are_not_truncated() {
    let mut ctx = context();
    let (i4t, i8t) = (int(&ctx, 4), int(&ctx, 8));
    let (_m, body, a) = module(&mut ctx, "top", &[("x", i4t), ("y", i8t)]);
    let mut accepted = Vec::new();

    // count = 2^64 + 1 truncates to 1, so the result width "matches".
    let count = attr(&ctx, 128, (1u128 << 64) + 1);
    let rep = ReplicateOp::new(&mut ctx, a[0], count, i4t);
    append(&ctx, body, &rep);
    if no_panic(|| verify_op(&rep, &ctx).is_ok()) == Ok(true) {
        accepted.push("comb.replicate count = 2^64+1");
    }
    // low_bit = 2^64 truncates to 0.
    let low = attr(&ctx, 128, 1u128 << 64);
    let ext = ExtractOp::new(&mut ctx, a[1], low, i8t);
    append(&ctx, body, &ext);
    if no_panic(|| verify_op(&ext, &ctx).is_ok()) == Ok(true) {
        accepted.push("comb.extract low_bit = 2^64");
    }
    let low = attr(&ctx, 128, 1u128 << 64);
    let slice = SliceOp::new(&mut ctx, a[1], low, i8t);
    append(&ctx, body, &slice);
    if no_panic(|| verify_op(&slice, &ctx).is_ok()) == Ok(true) {
        accepted.push("hw.slice low_bit = 2^64");
    }
    assert!(
        accepted.is_empty(),
        "accepted by the verifier: {accepted:?}"
    );
}

#[test]
#[ignore = "known bug H10 (docs/soundness_audit.md): shared expressions are inlined at every use, so output grows exponentially"]
fn printer_output_is_linear_in_ir_size() {
    let mut ctx = context();
    let i8t = int(&ctx, 8);
    let (m, body, a) = module(&mut ctx, "top", &[("x", i8t)]);
    let mut value = a[0];
    for _ in 0..20 {
        let add = BinaryExprOp::new(&mut ctx, "+", value, value, i8t);
        append(&ctx, body, &add);
        value = add.result(&ctx);
    }
    let assign = AssignOp::new(&mut ctx, "y", value);
    append(&ctx, body, &assign);
    finish(&mut ctx, body, vec![]);
    let text = render(&ctx, &m);
    assert!(
        text.len() < 100_000,
        "22 IR ops rendered to {} bytes",
        text.len()
    );
}

#[test]
fn failed_lowering_leaves_the_module_unchanged() {
    let mut ctx = context();
    let (i1t, i4t, i8t, clk) = (int(&ctx, 1), int(&ctx, 4), int(&ctx, 8), clock(&ctx));
    let mem_ty = mem(&ctx, 16, i8t);
    let (m, body, a) = module(
        &mut ctx,
        "top",
        &[
            ("clk", clk),
            ("mem", mem_ty),
            ("addr", i4t),
            ("d", i8t),
            ("we", i1t),
        ],
    );
    let reg = CompRegOp::new(&mut ctx, a[0], a[3], i8t);
    append(&ctx, body, &reg);
    // The memory is a port, not an seq.hlmem, so lowering must fail. Since the
    // seq contract work the verifier rejects this first; lower_module also
    // checks memory sources itself before changing the module.
    let write = HLMemWriteOp::new(&mut ctx, a[0], a[1], a[2], a[3], a[4]);
    append(&ctx, body, &write);
    finish(&mut ctx, body, vec![]);
    let before = op_count(&ctx, &m);
    assert!(sv::lowering::lower_module(&mut ctx, &m).is_err());
    assert_eq!(
        op_count(&ctx, &m),
        before,
        "lowering failed but changed the module"
    );
}

#[test]
fn memory_handles_cannot_be_muxed() {
    let mut ctx = context();
    let (i1t, i8t) = (int(&ctx, 1), int(&ctx, 8));
    let mem_ty = mem(&ctx, 16, i8t);
    let (_m, body, a) = module(&mut ctx, "top", &[("sel", i1t)]);
    let first = HLMemOp::new(&mut ctx, mem_ty, "undefined");
    append(&ctx, body, &first);
    let second = HLMemOp::new(&mut ctx, mem_ty, "undefined");
    append(&ctx, body, &second);
    let (m1, m2) = (first.result(&ctx), second.result(&ctx));
    let mux = MuxOp::new(&mut ctx, a[0], m1, m2, mem_ty);
    append(&ctx, body, &mux);
    assert!(
        verify_op(&mux, &ctx).is_err(),
        "comb.mux of two memories verified"
    );
}

#[test]
#[ignore = "known bug M13 (docs/soundness_audit.md): non-integer types are declared as `logic logic` or in pliron syntax"]
fn non_integer_declarations_are_valid_sv() {
    let mut ctx = context();
    let clk = clock(&ctx);
    let (m, body, a) = module(&mut ctx, "top", &[("clk", clk)]);
    let comb = AlwaysCombOp::new(&mut ctx, "c2", a[0]);
    append(&ctx, body, &comb);
    finish(&mut ctx, body, vec![]);
    let Ok(text) = sv::printer::render_module(&ctx, &m) else {
        return;
    };
    assert!(
        !text.contains("logic logic"),
        "invalid declaration:\n{text}"
    );
}
