//! Soundness regression tests for the public lowering, printing, validation
//! and verification APIs.
//!
//! NOTE: Each test asserts the *correct* behaviour. Tests for bugs that are still
//! open are `#[ignore]`d with the finding ID from `docs/soundness_audit.md`,
//! so plain `cargo test` stays green while `cargo test -- --ignored` lists
//! every open soundness bug. When a bug is fixed, delete its `#[ignore]` line
//! and the test becomes a permanent regression guard.

use std::panic::{AssertUnwindSafe, catch_unwind};

use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        given_names::set_block_arg_name,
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
    comb::{ExtractOp, ReplicateOp},
    hw::{self, BitcastOp, ModuleOp, OutputOp},
    register_all,
    seq::{ClockType, CompRegOp, HLMemOp, HLMemReadOp, HLMemWriteOp, MemoryType},
    sv::{self, AssignOp, BinaryExprOp, CaseOp},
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
    let types = ports.iter().map(|(_, ty)| *ty).collect();
    let module = ModuleOp::new(ctx, name.try_into().unwrap(), types);
    let body = module.get_body(ctx);
    for (index, (port, _)) in ports.iter().enumerate() {
        set_block_arg_name(ctx, body, index, Some((*port).try_into().unwrap()));
    }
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
#[ignore = "known bug H3 (docs/soundness_audit.md): validate_module does not verify nested ops before reading their attributes"]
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
#[ignore = "known bug M3 (docs/soundness_audit.md): duplicate module symbols are accepted"]
fn validate_modules_rejects_duplicate_symbols() {
    let mut ctx = context();
    let (first, body1, _) = module(&mut ctx, "top", &[]);
    finish(&mut ctx, body1, vec![]);
    let (second, body2, _) = module(&mut ctx, "top", &[]);
    finish(&mut ctx, body2, vec![]);
    assert!(hw::validate_modules(&ctx, &[first, second]).is_err());
}

#[test]
#[ignore = "known bug H5 (docs/soundness_audit.md): hw.bitcast skips the width check when one side has no width, so a clock can become data"]
fn clock_cannot_be_bitcast_to_data() {
    let mut ctx = context();
    let (i1t, clk) = (int(&ctx, 1), clock(&ctx));
    let (_m, body, args) = module(&mut ctx, "top", &[("clk", clk)]);
    let cast = BitcastOp::new(&mut ctx, args[0], i1t);
    append(&ctx, body, &cast);
    assert!(verify_op(&cast, &ctx).is_err());
}

#[test]
#[ignore = "known bug H2 (docs/soundness_audit.md): width arithmetic overflows (debug: panic, release: accepted)"]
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
