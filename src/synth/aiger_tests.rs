//! The AIGER format, and the conversion of modules to and from it.

// The numbers are small, so the arithmetic on them cannot overflow.
#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use pliron::{
    basic_block::BasicBlock,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::verify_op,
    operation::Operation,
    printable::Printable,
    result::Result,
    r#type::{TypeHandle, Typed},
    value::Value,
};

use super::{
    aig_tests::{Evaluator, Rng, random_module},
    tests::{and, append, finish, outputs},
    *,
};
use crate::{
    comb::types::get_integer_width,
    hw::{InstanceOp, ModuleOp},
    seq::{ClockType, CompRegOp, FirRegOp, ResetType},
    test_support::{arg, constant, context, int_ty, module},
};

fn lit(code: u32) -> AigLit {
    AigLit::new(code / 2).unwrap().invert_if(code % 2 == 1)
}

fn output(code: u32) -> AigOutput {
    AigOutput {
        lit: lit(code),
        name: None,
    }
}

/// Every kind of latch, constants, names, and a difference that takes more
/// than one byte.
fn example() -> Aig {
    let latch = |next, init, name: Option<&str>| Latch {
        next: lit(next),
        init,
        name: name.map(str::to_string),
    };
    let mut inputs = vec![None; 100];
    inputs[1] = Some("a[3] or so".to_string());
    Aig {
        inputs,
        latches: vec![
            latch(208, LatchInit::Zero, None),
            latch(209, LatchInit::One, Some("q")),
            latch(1, LatchInit::Unknown, None),
        ],
        ands: vec![[lit(3), lit(2)], [lit(208), lit(1)]],
        outputs: vec![output(0), output(211)],
    }
}

/// The half adder of the format's specification.
#[test]
fn the_bytes_are_those_of_the_specification() {
    let aig = Aig {
        inputs: vec![Some("x".into()), Some("y".into())],
        latches: vec![],
        ands: vec![[lit(4), lit(2)], [lit(5), lit(3)], [lit(9), lit(7)]],
        outputs: vec![output(10), output(6)],
    };
    let bytes = aig.write().unwrap();
    assert_eq!(
        bytes,
        b"aig 5 2 0 2 3\n10\n6\n\x02\x02\x03\x02\x01\x02i0 x\ni1 y\n"
    );
    assert_eq!(Aig::read(&bytes).unwrap(), aig);
}

#[test]
fn a_file_keeps_the_whole_graph() {
    let aig = example();
    let mut bytes = aig.write().unwrap();
    assert_eq!(Aig::read(&bytes).unwrap(), aig);
    bytes.extend(b"c\nany \xff bytes");
    assert_eq!(Aig::read(&bytes).unwrap(), aig);
    let empty = Aig::default();
    assert_eq!(Aig::read(&empty.write().unwrap()).unwrap(), empty);
}

/// A damaged file gives an error or another valid graph, and never a panic.
#[test]
fn damaged_files_do_not_panic() {
    let bytes = example().write().unwrap();
    let table = bytes.windows(3).position(|w| w == b"i1 ").unwrap();
    for end in 0..bytes.len() {
        let read = Aig::read(&bytes[..end]);
        assert!(end >= table || read.is_err(), "cut at {end}");
    }
    for at in 0..bytes.len() {
        for value in [0, 1, b' ', b'\n', b'0', b'9', 0x7f, 0x80, 0xff] {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            if let Ok(aig) = Aig::read(&damaged) {
                aig.check().unwrap();
            }
        }
    }
}

#[test]
fn malformed_files_are_rejected() {
    for (file, part) in [
        (&b""[..], "middle of a line"),
        (b"aag 0 0 0 0 0\n", "ASCII"),
        (b"abc 0 0 0 0 0\n", "must start with"),
        (b"aig 0 0 0 0\n", "five numbers"),
        (b"aig 0 0 0 +0 0\n", "malformed number"),
        (b"aig 2 1 0 0 0\n", "M = I + L + A"),
        (b"aig 4294967295 4294967295 1 0 0\n0\n", "M = I + L + A"),
        (b"aig 4294967295 4294967295 0 0 0\n", "inputs"),
        (b"aig 0 0 0 0 0 1\n0\n", "bad states"),
        (b"aig 1 0 1 0 0\n0 3\n", "initial value"),
        (b"aig 1 0 1 0 0\n0 1 1\n", "initial value"),
        (b"aig 0 0 0 1 0\n2\n", "does not exist"),
        (b"aig 1 0 0 0 1\n\x00\x00", "invalid graph"),
        (b"aig 1 0 0 0 1\n\x03\x00", "AND is malformed"),
        (b"aig 1 0 0 0 1\n\xff\xff\xff\xff\xff\x00", "malformed"),
        (b"aig 1 1 0 0 0\ni1 a\n", "valid symbol"),
        (b"aig 1 1 0 0 0\ni0 a\ni0 b\n", "valid symbol"),
        (b"aig 0 0 0 0 0\n\n", "valid symbol"),
    ] {
        let error = Aig::read(file).unwrap_err().to_string();
        assert!(error.contains(part), "expected '{part}' in: {error}");
    }
}

#[test]
fn invalid_graphs_are_not_written() {
    let with = |f: fn(&mut Aig)| {
        let mut aig = example();
        f(&mut aig);
        aig.write().unwrap_err().to_string()
    };
    assert!(with(|a| a.ands[0] = [lit(2), lit(3)]).contains("operands"));
    assert!(with(|a| a.ands[0] = [lit(208), lit(2)]).contains("operands"));
    assert!(with(|a| a.outputs[0].lit = lit(212)).contains("does not exist"));
    assert!(with(|a| a.latches[0].next = lit(212)).contains("does not exist"));
    assert!(with(|a| a.inputs[0] = Some("a\nb".into())).contains("name"));
}

// ---------------------------------------------------------------------------
// Modules
// ---------------------------------------------------------------------------

/// The latches after a clock edge, and the outputs before it.
fn run(aig: &Aig, inputs: &[bool], latches: &[bool]) -> (Vec<bool>, Vec<bool>) {
    let mut vars = vec![false];
    vars.extend(inputs);
    vars.extend(latches);
    let get = |vars: &[bool], l: AigLit| vars[l.var() as usize] != l.is_inverted();
    for [a, b] in &aig.ands {
        vars.push(get(&vars, *a) && get(&vars, *b));
    }
    (
        aig.latches.iter().map(|l| get(&vars, l.next)).collect(),
        aig.outputs.iter().map(|o| get(&vars, o.lit)).collect(),
    )
}

fn bits(ctx: &Context, v: Value, x: u128) -> Vec<bool> {
    let width = get_integer_width(ctx, v.get_type(ctx)).unwrap();
    (0..width).map(|i| x >> i & 1 == 1).collect()
}

fn export_error(ctx: &Context, m: &ModuleOp) -> String {
    let error = module_to_aig(ctx, m, InitialState::Unknown).unwrap_err();
    error.disp(ctx).to_string()
}

fn import(ctx: &mut Context, aig: &Aig) -> Result<ModuleOp> {
    aig_to_module(ctx, aig, "imported".try_into().unwrap())
}

/// On random modules: the graph computes what the module does, and importing
/// it gives a module with the same graph.
#[test]
fn modules_round_trip() {
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    for round in 0..100 {
        let mut ctx = context();
        let (m, body) = random_module(&mut ctx, &mut rng, false);
        lower_to_strict_aig(&mut ctx, body).unwrap();
        let aig = module_to_aig(&ctx, &m, InitialState::Unknown).unwrap();
        compare(&ctx, body, &aig, &mut rng);

        let read = Aig::read(&aig.write().unwrap()).unwrap();
        assert_eq!(read, aig, "round {round}");
        let back = import(&mut ctx, &read).unwrap();
        verify_op(&back, &ctx).unwrap_or_else(|e| panic!("round {round}: {}", e.disp(&ctx)));
        check_form(&ctx, &back, Form::StrictAig).unwrap();
        let again = module_to_aig(&ctx, &back, InitialState::Unknown).unwrap();
        assert_eq!(again, aig, "round {round}");
    }
}

/// Check one step of `aig` from random states against the ops of `body`,
/// which has two i4 registers: the second is reset to 0 by argument 1.
fn compare(ctx: &Context, body: Ptr<BasicBlock>, aig: &Aig, rng: &mut Rng) {
    let args: Vec<Value> = body.deref(ctx).arguments().collect();
    let reg = |op: Ptr<Operation>| {
        Operation::is_op::<CompRegOp>(op, ctx) || Operation::is_op::<FirRegOp>(op, ctx)
    };
    let regs: Vec<_> = body.deref(ctx).iter(ctx).filter(|op| reg(*op)).collect();
    assert_eq!(regs.len(), 2);
    for _ in 0..10 {
        let mut known = HashMap::new();
        let mut choose = |v: Value, rng: &mut Rng| {
            let width = get_integer_width(ctx, v.get_type(ctx)).unwrap();
            let x = (0..width).fold(0, |acc, _| acc << 1 | rng.below(2) as u128);
            known.insert(v, x);
            bits(ctx, v, x)
        };
        let reset = rng.below(2) == 1;
        let mut inputs = vec![reset];
        for v in &args[2..] {
            inputs.extend(choose(*v, rng));
        }
        let mut latches = Vec::new();
        for op in &regs {
            latches.extend(choose(op.deref(ctx).get_result(0), rng));
        }
        let mut e = Evaluator { ctx, known };
        let mut value = |v: Value| bits(ctx, v, e.value(v));
        let outs: Vec<bool> = outputs(ctx, body)
            .into_iter()
            .flat_map(&mut value)
            .collect();
        let mut next = value(regs[0].deref(ctx).get_operand(1));
        let d = value(regs[1].deref(ctx).get_operand(1));
        next.extend(d.into_iter().map(|d| d && !reset));
        assert_eq!(run(aig, &inputs, &latches), (next, outs));
    }
}

/// A 2-bit register with the reset value 0b01.
fn with_reset(ctx: &mut Context, is_async: bool, polarity: &str) -> ModuleOp {
    let (clock, reset) = (ClockType::get(ctx).into(), ResetType::get(ctx).into());
    let i2 = int_ty(ctx, 2);
    let (m, body) = module(ctx, "t", vec![clock, reset, i2]);
    let v: Vec<Value> = (0..3).map(|i| arg(ctx, body, i)).collect();
    let value = constant(ctx, body, 2, 0b01);
    let q = FirRegOp::new(ctx, v[0], v[2], v[1], value, i2, is_async, polarity);
    append(ctx, body, &q);
    q.result(ctx).set_name(ctx, Some("q".try_into().unwrap()));
    let p = CompRegOp::new(ctx, v[0], v[2], i2);
    append(ctx, body, &p);
    finish(ctx, &m, body, &[q.result(ctx), p.result(ctx)]);
    m
}

#[test]
fn a_reset_becomes_logic() {
    for (is_async, polarity) in [(false, "active_high"), (true, "active_low")] {
        let mut ctx = context();
        let m = with_reset(&mut ctx, is_async, polarity);
        let aig = module_to_aig(&ctx, &m, InitialState::Unknown).unwrap();
        for i in 0..8u8 {
            let d = [i & 1 == 1, i & 2 == 2];
            let reset = i & 4 == 4;
            let active = reset == (polarity == "active_high");
            let q = if active { [true, false] } else { d };
            let (next, _) = run(&aig, &[reset, d[0], d[1]], &[false; 4]);
            assert_eq!(next, [q[0], q[1], d[0], d[1]]);
        }

        let inits = |initial| -> Vec<LatchInit> {
            let aig = module_to_aig(&ctx, &m, initial).unwrap();
            assert_eq!(Aig::read(&aig.write().unwrap()).unwrap(), aig);
            aig.latches.iter().map(|l| l.init).collect()
        };
        use LatchInit::*;
        assert_eq!(inits(InitialState::Unknown), [Unknown; 4]);
        assert_eq!(inits(InitialState::Reset), [One, Zero, Unknown, Unknown]);
    }
}

#[test]
fn bits_are_named_after_their_word() {
    let mut ctx = context();
    let m = with_reset(&mut ctx, false, "active_high");
    let aig = module_to_aig(&ctx, &m, InitialState::Unknown).unwrap();
    let names = |names: Vec<Option<String>>| -> Vec<String> {
        names.into_iter().map(Option::unwrap_or_default).collect()
    };
    assert_eq!(names(aig.inputs.clone()), ["in1", "in2[0]", "in2[1]"]);
    let latches = aig.latches.iter().map(|l| l.name.clone()).collect();
    assert_eq!(names(latches), ["q[0]", "q[1]", "", ""]);
    let outs = aig.outputs.iter().map(|o| o.name.clone()).collect();
    assert_eq!(names(outs), ["out0[0]", "out0[1]", "out1[0]", "out1[1]"]);
}

#[test]
fn imported_bits_are_grouped_by_name() {
    let mut ctx = context();
    let named = |names: &[&str]| -> Vec<Option<String>> {
        let name = |n: &&str| (!n.is_empty()).then(|| n.to_string());
        names.iter().map(name).collect()
    };
    let aig = Aig {
        // Two words, a gap in the bits, a name that is not an identifier, no
        // name, and two names that are taken.
        inputs: named(&[
            "a[0]", "a[1]", "b[0]", "b[2]", "u.x[0]", "u.x[1]", "", "clock", "a[1]", "0",
        ]),
        latches: named(&["u.q[0]", "u.q[1]", ""])
            .into_iter()
            .map(|name| Latch {
                next: lit(3),
                init: LatchInit::Unknown,
                name,
            })
            .collect(),
        ands: vec![],
        outputs: vec![output(1), output(0), output(2)],
    };
    let m = import(&mut ctx, &aig).unwrap();
    verify_op(&m, &ctx).unwrap();
    let ports = m.ports(&ctx).unwrap();
    let show = |ports: &[crate::hw::StructField]| -> Vec<String> {
        let show = |p: &crate::hw::StructField| format!("{}: {}", p.name, p.ty.disp(&ctx));
        ports.iter().map(show).collect()
    };
    let inputs = show(&ports.inputs);
    assert!(inputs[0].starts_with("clock: "), "{inputs:?}");
    let widths: Vec<(String, u32)> = ports.inputs[1..]
        .iter()
        .map(|p| (p.name.to_string(), get_integer_width(&ctx, p.ty).unwrap()))
        .collect();
    let expected = [
        ("a", 2),
        ("b", 1),
        ("b_2_", 1),
        ("u_x", 2),
        ("i6", 1),
        ("clock_1", 1),
        ("a_1_", 1),
        ("_0", 1),
    ];
    assert_eq!(widths, expected.map(|(n, w)| (n.to_string(), w)));
    let outs: Vec<String> = ports.outputs.iter().map(|p| p.name.to_string()).collect();
    assert_eq!(outs, ["o0", "o1", "o2"]);
    let again = module_to_aig(&ctx, &m, InitialState::Unknown).unwrap();
    assert_eq!(again.latches[1].name.as_deref(), Some("u_q[1]"));
    assert_eq!(again.latches[2].name, None);
    let lits = |aig: &Aig| aig.outputs.iter().map(|o| o.lit).collect::<Vec<_>>();
    assert_eq!(lits(&again), lits(&aig));
}

/// Redundant ANDs stay, and a port that goes straight to an output or a
/// register needs no routing.
#[test]
fn an_import_keeps_the_structure() {
    let mut ctx = context();
    let mut aig = Aig {
        inputs: vec![Some("a[0]".into()), Some("a[1]".into())],
        latches: vec![],
        ands: vec![
            [lit(4), lit(2)],
            [lit(4), lit(2)],
            [lit(8), lit(8)],
            [lit(10), lit(1)],
            [lit(12), lit(0)],
        ],
        outputs: vec![output(7), output(14)],
    };
    for o in 0..2u32 {
        aig.outputs.push(AigOutput {
            lit: lit(2 + 2 * o),
            name: Some(format!("y[{o}]")),
        });
    }
    let m = import(&mut ctx, &aig).unwrap();
    verify_op(&m, &ctx).unwrap();
    let body = m.get_body(&ctx);
    assert_eq!(outputs(&ctx, body)[2], arg(&ctx, body, 0));
    let mut again = module_to_aig(&ctx, &m, InitialState::Unknown).unwrap();
    again.outputs[0].name = None;
    again.outputs[1].name = None;
    assert_eq!(again, aig);
}

#[test]
fn an_initial_value_cannot_be_imported() {
    let mut ctx = context();
    let aig = Aig {
        latches: vec![Latch {
            next: lit(2),
            init: LatchInit::Zero,
            name: None,
        }],
        ..Aig::default()
    };
    let error = import(&mut ctx, &aig).err().unwrap();
    let error = error.disp(&ctx).to_string();
    assert!(error.contains("latch 0 has an initial value"), "{error}");
}

#[test]
fn what_aiger_cannot_say_is_an_error() {
    // Two clocks, a clock output, an instance, and a module in another form.
    let mut ctx = context();
    let clock: TypeHandle = ClockType::get(&ctx).into();
    let (i1, i2) = (int_ty(&ctx, 1), int_ty(&ctx, 2));
    type Build<'a> = &'a dyn Fn(&mut Context, Ptr<BasicBlock>, &[Value]) -> Vec<Value>;
    let mut make = |f: Build| {
        let (m, body) = module(&mut ctx, "t", vec![clock, clock, i1, i2]);
        let v: Vec<Value> = (0..4).map(|i| arg(&ctx, body, i)).collect();
        let outs = f(&mut ctx, body, &v);
        finish(&mut ctx, &m, body, &outs);
        verify_op(&m, &ctx).unwrap();
        export_error(&ctx, &m)
    };
    let clocks = make(&|ctx, body, v| {
        let regs = [v[0], v[1]].map(|clock| CompRegOp::new(ctx, clock, v[2], i1));
        regs.iter().for_each(|r| append(ctx, body, r));
        regs.iter().map(|r| r.result(ctx)).collect()
    });
    assert!(clocks.contains("single clock"), "{clocks}");
    let output = make(&|_, _, v| vec![v[0]]);
    assert!(output.contains("clock output (out0)"), "{output}");
    let instance = make(&|ctx, body, v| {
        let name: pliron::identifier::Identifier = "child".try_into().unwrap();
        let op = InstanceOp::new(
            ctx,
            "u".to_string().into(),
            name.into(),
            vec![v[2]],
            vec![i1],
        );
        append(ctx, body, &op);
        op.results(ctx)
    });
    assert!(instance.contains("must be flattened"), "{instance}");
    let form = make(&|ctx, body, v| vec![and(ctx, body, &[(v[3], true)], i2)]);
    assert!(form.contains("bit-blasted form"), "{form}");
}

#[test]
fn a_synchronous_reset_can_become_logic_in_the_module() {
    for polarity in ["active_high", "active_low"] {
        let mut ctx = context();
        let m = with_reset(&mut ctx, false, polarity);
        let before = module_to_aig(&ctx, &m, InitialState::Unknown).unwrap();
        let body = m.get_body(&ctx);
        assert_eq!(lower_sync_resets(&mut ctx, body).unwrap(), 1);
        assert_eq!(lower_sync_resets(&mut ctx, body).unwrap(), 0);
        check_form(&ctx, &m, Form::Synth).unwrap();
        lower_to_strict_aig(&mut ctx, body).unwrap();
        assert!(
            !body
                .deref(&ctx)
                .iter(&ctx)
                .any(|op| Operation::is_op::<FirRegOp>(op, &ctx))
        );
        let after = module_to_aig(&ctx, &m, InitialState::Unknown).unwrap();
        // The constant is folded: one AND for each bit with a reset.
        assert_eq!(after.ands.len(), 2);
        let names = |aig: &Aig| {
            aig.latches
                .iter()
                .map(|l| l.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&after), names(&before));
        for i in 0..8u8 {
            let inputs = [i & 1 == 1, i & 2 == 2, i & 4 == 4];
            let state = [false; 4];
            assert_eq!(run(&after, &inputs, &state), run(&before, &inputs, &state));
        }
    }
}

#[test]
fn an_asynchronous_reset_stays() {
    let mut ctx = context();
    let m = with_reset(&mut ctx, true, "active_high");
    let body = m.get_body(&ctx);
    let before = m.disp(&ctx).to_string();
    assert_eq!(lower_sync_resets(&mut ctx, body).unwrap(), 0);
    assert_eq!(m.disp(&ctx).to_string(), before);
}
