use pliron::r#type::TypedHandle;
use pliron::{
    builtin::types::{IntegerType, Signedness},
    context::Context,
    op::{Op, verify_op},
    r#type::{TypeHandle, Typed},
};
use pliron_circt::hw::ModuleType;
use pliron_circt::{
    hw::{ModuleOp, OutputOp},
    register_all,
    seq::{
        ClockGateOp, ClockType, CompRegOp, FirRegOp, FromResetOp, HLMemOp, HLMemReadOp,
        HLMemWriteOp, MemoryType, ResetType, ToResetOp,
    },
};

/// A module signature with inputs `in0`, `in1`, ... of `types` and no outputs
/// (outputs are declared later with `declare_numbered_outputs`).
fn signature(ctx: &Context, types: Vec<TypeHandle>) -> TypedHandle<ModuleType> {
    let names: Vec<String> = (0..types.len()).map(|i| format!("in{i}")).collect();
    let ports: Vec<(&str, TypeHandle)> = names.iter().map(String::as_str).zip(types).collect();
    ModuleType::from_ports(ctx, &ports, &[]).unwrap()
}

#[test]
// Proves that clock gating and an ordinary register compose with explicit
// clock identity and preserve the register result type.
fn test_seq_clock_gate_and_compreg() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let clock_ty: TypeHandle = ClockType::get(&ctx).into();
    let reset_ty: TypeHandle = ResetType::get(&ctx).into();
    let i1_ty: TypeHandle = IntegerType::get(&ctx, 1, Signedness::Signless).into();
    let i8_ty: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    assert_ne!(clock_ty, reset_ty);
    assert_ne!(clock_ty, i1_ty);

    let sig = signature(&ctx, vec![clock_ty, i8_ty, i1_ty]);

    let module = ModuleOp::new(&mut ctx, "seq_test".try_into().unwrap(), sig);
    let body = module.get_body(&ctx);
    let clock = module.get_input(&ctx, 0);
    let input = module.get_input(&ctx, 1);
    let enable = module.get_input(&ctx, 2);

    let gate = ClockGateOp::new(&mut ctx, clock, enable, clock_ty);
    let gated_clock = gate.result(&ctx);
    let reg = CompRegOp::new(&mut ctx, gated_clock, input, i8_ty);
    let registered_value = reg.result(&ctx);
    let output = OutputOp::new(&mut ctx, vec![registered_value, gated_clock]);
    gate.get_operation().insert_at_back(body, &ctx);
    reg.get_operation().insert_at_back(body, &ctx);
    output.get_operation().insert_at_back(body, &ctx);

    assert_eq!(gate.result(&ctx).get_type(&ctx), clock_ty);
    assert_eq!(reg.result(&ctx).get_type(&ctx), i8_ty);
    module.declare_numbered_outputs(&ctx).unwrap();
    verify_op(&module, &ctx).expect("seq operations should compose in an hw.module");
}

#[test]
// Proves that reset policy, abstract memory identity, synchronous reads, and
// enabled writes can coexist in one verified hardware module.
fn test_seq_reset_register_and_memory_operations() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let clock_ty: TypeHandle = ClockType::get(&ctx).into();
    let reset_ty: TypeHandle = ResetType::get(&ctx).into();
    let i1_ty: TypeHandle = IntegerType::get(&ctx, 1, Signedness::Signless).into();
    let i4_ty: TypeHandle = IntegerType::get(&ctx, 4, Signedness::Signless).into();
    let i8_ty: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let memory_ty: TypeHandle = MemoryType::get(&ctx, 16, i8_ty).into();

    let sig = signature(&ctx, vec![clock_ty, reset_ty, i8_ty, i8_ty, i4_ty, i1_ty]);

    let module = ModuleOp::new(&mut ctx, "seq_memory_test".try_into().unwrap(), sig);
    let body = module.get_body(&ctx);
    let clock = module.get_input(&ctx, 0);
    let reset = module.get_input(&ctx, 1);
    let input = module.get_input(&ctx, 2);
    let reset_value = module.get_input(&ctx, 3);
    let address = module.get_input(&ctx, 4);
    let enable = module.get_input(&ctx, 5);

    let register = FirRegOp::new(
        &mut ctx,
        clock,
        input,
        reset,
        reset_value,
        i8_ty,
        false,
        "active_high",
    );
    let memory = HLMemOp::new(&mut ctx, memory_ty, "read-first");
    let memory_handle = memory.result(&ctx);
    let read = HLMemReadOp::new(&mut ctx, clock, memory_handle, address, i8_ty);
    let read_value = read.result(&ctx);
    let write = HLMemWriteOp::new(&mut ctx, clock, memory_handle, address, input, enable);
    let register_value = register.result(&ctx);
    let output = OutputOp::new(&mut ctx, vec![register_value, read_value]);

    register.get_operation().insert_at_back(body, &ctx);
    memory.get_operation().insert_at_back(body, &ctx);
    read.get_operation().insert_at_back(body, &ctx);
    write.get_operation().insert_at_back(body, &ctx);
    output.get_operation().insert_at_back(body, &ctx);

    let memory_handle_type = memory_ty.deref(&ctx);
    let memory = memory_handle_type
        .downcast_ref::<MemoryType>()
        .expect("memory handle should have the seq.mem type");
    assert_eq!(memory.depth(), 16);
    assert_eq!(memory.element_type(), i8_ty);
    assert_eq!(register.result(&ctx).get_type(&ctx), i8_ty);
    assert_eq!(read.result(&ctx).get_type(&ctx), i8_ty);
    module.declare_numbered_outputs(&ctx).unwrap();
    verify_op(&module, &ctx).expect("complete seq operation graph should verify");
}

#[test]
// Proves that the semantic verifier rejects a data value used as a clock.
fn test_seq_rejects_non_clock_register_input() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let clock_ty: TypeHandle = ClockType::get(&ctx).into();
    let i8_ty: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let sig = signature(&ctx, vec![i8_ty, i8_ty]);
    let module = ModuleOp::new(&mut ctx, "seq_invalid_clock".try_into().unwrap(), sig);
    let body = module.get_body(&ctx);
    let invalid_clock = module.get_input(&ctx, 0);
    let input = module.get_input(&ctx, 1);
    let register = CompRegOp::new(&mut ctx, invalid_clock, input, i8_ty);
    let register_value = register.result(&ctx);
    let output = OutputOp::new(&mut ctx, vec![register_value]);
    register.get_operation().insert_at_back(body, &ctx);
    output.get_operation().insert_at_back(body, &ctx);

    assert_ne!(invalid_clock.get_type(&ctx), clock_ty);
    module.declare_numbered_outputs(&ctx).unwrap();
    assert!(verify_op(&module, &ctx).is_err());
}

#[test]
// Proves that reset polarity and memory collision policy accept only the
// documented finite vocabularies.
fn test_seq_rejects_unknown_policy_attributes() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let clock_ty: TypeHandle = ClockType::get(&ctx).into();
    let reset_ty: TypeHandle = ResetType::get(&ctx).into();
    let i8_ty: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let sig = signature(&ctx, vec![clock_ty, reset_ty, i8_ty, i8_ty]);
    let module = ModuleOp::new(&mut ctx, "seq_invalid_policy".try_into().unwrap(), sig);
    let body = module.get_body(&ctx);
    let clock = module.get_input(&ctx, 0);
    let reset = module.get_input(&ctx, 1);
    let input = module.get_input(&ctx, 2);
    let reset_value = module.get_input(&ctx, 3);
    let register = FirRegOp::new(
        &mut ctx,
        clock,
        input,
        reset,
        reset_value,
        i8_ty,
        false,
        "active_middle",
    );
    let register_value = register.result(&ctx);
    let output = OutputOp::new(&mut ctx, vec![register_value]);
    register.get_operation().insert_at_back(body, &ctx);
    output.get_operation().insert_at_back(body, &ctx);

    module.declare_numbered_outputs(&ctx).unwrap();

    assert!(verify_op(&module, &ctx).is_err());

    // The policies of a memory.
    let memory_ty: TypeHandle = MemoryType::get(&ctx, 4, i8_ty).into();
    for (read, write, valid) in [
        ("read-first", "last-wins", true),
        ("write-first", "undefined", true),
        ("undefined", "last-wins", true),
        ("last-wins", "undefined", false),
        ("read-first", "first-wins", false),
        ("read-first", "", false),
    ] {
        let memory = HLMemOp::new(&mut ctx, memory_ty, read);
        // `new` chooses the policy that promises nothing.
        assert_eq!(
            String::from(memory.write_conflict(&ctx).unwrap()),
            "undefined"
        );
        memory.set_write_conflict(&ctx, write);
        assert_eq!(verify_op(&memory, &ctx).is_ok(), valid, "{read} {write}");
    }
}

// -----------------------------------------------------------------------------
// seq state contract (audit M5, rest of H12)
// -----------------------------------------------------------------------------

mod contract {
    use core::num::NonZero;

    use pliron::{
        basic_block::BasicBlock,
        builtin::{
            attributes::IntegerAttr,
            types::{IntegerType, Signedness},
        },
        context::{Context, Ptr},
        op::{Op, verify_op},
        r#type::TypeHandle,
        utils::apint::APInt,
        value::Value,
    };
    use pliron_circt::{
        hw::{ConcatOp, ConstantOp, ModuleOp, ModuleType, OutputOp},
        register_all,
        seq::{ClockType, FirRegOp, HLMemOp, HLMemReadOp, HLMemWriteOp, MemoryType, ResetType},
    };

    fn ctx() -> Context {
        let mut ctx = Context::new();
        register_all(&mut ctx);
        ctx
    }

    fn int(ctx: &Context, w: u32) -> TypeHandle {
        IntegerType::get(ctx, w, Signedness::Signless).into()
    }

    fn mem(ctx: &Context, depth: u64, elem: TypeHandle) -> TypeHandle {
        MemoryType::get(ctx, depth, elem).into()
    }

    fn constant(ctx: &mut Context, body: Ptr<BasicBlock>, w: u32, v: u64) -> Value {
        let ty = IntegerType::get(ctx, w, Signedness::Signless);
        let k = ConstantOp::new(
            ctx,
            IntegerAttr::new(ty, APInt::from_u64(v, NonZero::new(w as usize).unwrap())),
        );
        k.get_operation().insert_at_back(body, ctx);
        k.result(ctx)
    }

    /// A module with ports `(clk, rst, d: i8, addr: <addr>)` and no outputs;
    /// `build` fills in the body.
    fn module(
        ctx: &mut Context,
        addr: TypeHandle,
        build: impl FnOnce(&mut Context, Ptr<BasicBlock>, Vec<Value>),
    ) -> ModuleOp {
        let (clk, rst, i8t) = (
            ClockType::get(ctx).into(),
            ResetType::get(ctx).into(),
            int(ctx, 8),
        );
        let sig = ModuleType::from_ports(
            ctx,
            &[("clk", clk), ("rst", rst), ("d", i8t), ("addr", addr)],
            &[],
        )
        .unwrap();
        let m = ModuleOp::new(ctx, "top".try_into().unwrap(), sig);
        let body = m.get_body(ctx);
        let args = (0..4).map(|i| m.get_input(ctx, i)).collect();
        build(ctx, body, args);
        let out = OutputOp::new(ctx, vec![]);
        out.get_operation().insert_at_back(body, ctx);
        m
    }

    fn firreg(
        ctx: &mut Context,
        body: Ptr<BasicBlock>,
        a: &[Value],
        reset_value: Value,
        is_async: bool,
    ) {
        let t = int(ctx, 8);
        let reg = FirRegOp::new(
            ctx,
            a[0],
            a[2],
            a[1],
            reset_value,
            t,
            is_async,
            "active_high",
        );
        reg.get_operation().insert_at_back(body, ctx);
    }

    fn error(ctx: &Context, m: &ModuleOp) -> String {
        verify_op(m, ctx)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn async_reset_needs_a_constant_reset_value() {
        let mut ctx = ctx();
        let i4t = int(&ctx, 4);
        let m = module(&mut ctx, i4t, |ctx, body, a| {
            firreg(ctx, body, &a, a[2], true)
        });
        assert!(error(&ctx, &m).contains("requires a constant reset_value"));
    }

    #[test]
    fn async_reset_accepts_constant_expressions() {
        let mut ctx = ctx();
        let i4t = int(&ctx, 4);
        let m = module(&mut ctx, i4t, |ctx, body, a| {
            let k = constant(ctx, body, 8, 0x5a);
            firreg(ctx, body, &a, k, true);
            // A concatenation of constants is also a constant.
            let hi = constant(ctx, body, 4, 0xa);
            let lo = constant(ctx, body, 4, 0x5);
            let t = int(ctx, 8);
            let cat = ConcatOp::new(ctx, vec![hi, lo], t);
            cat.get_operation().insert_at_back(body, ctx);
            firreg(ctx, body, &a, cat.result(ctx), true);
        });
        verify_op(&m, &ctx).unwrap();
    }

    #[test]
    fn sync_reset_accepts_any_reset_value() {
        let mut ctx = ctx();
        let i4t = int(&ctx, 4);
        let m = module(&mut ctx, i4t, |ctx, body, a| {
            firreg(ctx, body, &a, a[2], false)
        });
        verify_op(&m, &ctx).unwrap();
    }

    /// A memory of `depth` entries with one read and one write port at `addr`.
    fn memory_module(ctx: &mut Context, depth: u64, addr: TypeHandle) -> ModuleOp {
        module(ctx, addr, |ctx, body, a| {
            let i8t = int(ctx, 8);
            let m = HLMemOp::new(ctx, mem(ctx, depth, i8t), "read-first");
            m.get_operation().insert_at_back(body, ctx);
            let handle = m.result(ctx);
            let read = HLMemReadOp::new(ctx, a[0], handle, a[3], i8t);
            read.get_operation().insert_at_back(body, ctx);
            let en = constant(ctx, body, 1, 1);
            let write = HLMemWriteOp::new(ctx, a[0], handle, a[3], a[2], en);
            write.get_operation().insert_at_back(body, ctx);
        })
    }

    #[test]
    fn address_width_must_cover_the_depth() {
        let mut ctx = ctx();
        let (i3, i4, i8) = (int(&ctx, 3), int(&ctx, 4), int(&ctx, 8));
        let narrow = memory_module(&mut ctx, 16, i3);
        assert!(
            error(&ctx, &narrow).contains("needs at least 4"),
            "{}",
            error(&ctx, &narrow)
        );
        verify_op(&memory_module(&mut ctx, 16, i4), &ctx).unwrap();
        verify_op(&memory_module(&mut ctx, 16, i8), &ctx).unwrap();
        // 17 entries need 5 bits; one entry still needs a 1-bit address.
        let i1 = int(&ctx, 1);
        let seventeen = memory_module(&mut ctx, 17, i4);
        assert!(error(&ctx, &seventeen).contains("needs at least 5"));
        verify_op(&memory_module(&mut ctx, 1, i1), &ctx).unwrap();
    }

    #[test]
    fn address_must_be_a_signless_integer() {
        let mut ctx = ctx();
        let signed: TypeHandle = IntegerType::get(&ctx, 4, Signedness::Signed).into();
        let m = memory_module(&mut ctx, 16, signed);
        assert!(error(&ctx, &m).contains("signless integer"));
    }

    #[test]
    fn depth_must_be_positive() {
        let mut ctx = ctx();
        let i4 = int(&ctx, 4);
        let m = memory_module(&mut ctx, 0, i4);
        assert!(error(&ctx, &m).contains("depth must be positive"));
    }

    #[test]
    fn memory_operand_must_come_from_hlmem() {
        let mut ctx = ctx();
        // A memory handle that is a module port: rejected both by the port
        // rule and by the memory-source rule on the read itself.
        let (clk, i4t, i8t) = (ClockType::get(&ctx).into(), int(&ctx, 4), int(&ctx, 8));
        let mem_ty = mem(&ctx, 16, i8t);
        let sig = ModuleType::from_ports(&ctx, &[("clk", clk), ("m", mem_ty), ("addr", i4t)], &[])
            .unwrap();
        let m = ModuleOp::new(&mut ctx, "top".try_into().unwrap(), sig);
        let body = m.get_body(&ctx);
        let (c, port, addr) = (
            m.get_input(&ctx, 0),
            m.get_input(&ctx, 1),
            m.get_input(&ctx, 2),
        );
        let read = HLMemReadOp::new(&mut ctx, c, port, addr, i8t);
        read.get_operation().insert_at_back(body, &ctx);
        let read_err = verify_op(&read, &ctx).unwrap_err().to_string();
        assert!(
            read_err.contains("must be the result of a seq.hlmem"),
            "{read_err}"
        );
        let out = OutputOp::new(&mut ctx, vec![]);
        out.get_operation().insert_at_back(body, &ctx);
        // Nested ops are verified first, so the module reports the read's
        // error; the port rule is covered by the next test.
        assert!(!error(&ctx, &m).is_empty());
    }

    #[test]
    fn memory_cannot_be_a_module_output() {
        let mut ctx = ctx();
        let i8t = int(&ctx, 8);
        let mem_ty = mem(&ctx, 16, i8t);
        let sig = ModuleType::from_ports(&ctx, &[], &[("m", mem_ty)]).unwrap();
        let m = ModuleOp::new(&mut ctx, "top".try_into().unwrap(), sig);
        let body = m.get_body(&ctx);
        let hl = HLMemOp::new(&mut ctx, mem_ty, "read-first");
        hl.get_operation().insert_at_back(body, &ctx);
        let handle = hl.result(&ctx);
        let out = OutputOp::new(&mut ctx, vec![handle]);
        out.get_operation().insert_at_back(body, &ctx);
        assert!(error(&ctx, &m).contains("memories cannot be module ports"));
    }
}

#[test]
// A reset can be read as data, inverted there, and used as a reset again. The
// types of both ends are checked.
fn a_reset_can_be_read_as_data_and_back() {
    let mut ctx = Context::new();
    register_all(&mut ctx);
    let reset_ty: TypeHandle = ResetType::get(&ctx).into();
    let i1_ty: TypeHandle = IntegerType::get(&ctx, 1, Signedness::Signless).into();
    let sig = signature(&ctx, vec![reset_ty, i1_ty]);
    let module = ModuleOp::new(&mut ctx, "resets".try_into().unwrap(), sig);
    let (reset, bit) = (module.get_input(&ctx, 0), module.get_input(&ctx, 1));

    let level = FromResetOp::new(&mut ctx, reset);
    assert_eq!(level.result(&ctx).get_type(&ctx), i1_ty);
    verify_op(&level, &ctx).unwrap();
    let level = level.result(&ctx);
    let back = ToResetOp::new(&mut ctx, level);
    assert_eq!(back.result(&ctx).get_type(&ctx), reset_ty);
    verify_op(&back, &ctx).unwrap();

    let wrong = FromResetOp::new(&mut ctx, bit);
    assert!(verify_op(&wrong, &ctx).is_err());
    let wrong = ToResetOp::new(&mut ctx, reset);
    assert!(verify_op(&wrong, &ctx).is_err());
}
