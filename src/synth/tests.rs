//! Tests of the `synth` dialect: every verifier rule, every
//! canonicalization, and every form rule.

use std::collections::HashMap;

use pliron::{
    basic_block::BasicBlock,
    builtin::attributes::{BoolAttr, StringAttr, VecAttr},
    combine::Parser,
    common_traits::Named,
    context::{Context, Ptr},
    irfmt::parsers::spaced,
    linked_list::ContainsLinkedList,
    location::Source,
    op::{Op, verify_op},
    operation::Operation,
    parsable::{State, state_stream_from_iterator},
    printable::Printable,
    r#type::TypeHandle,
    utils::apint::APInt,
    value::Value,
};

use super::*;
use crate::{
    comb::{AddOp, ConcatOp, ExtractOp, ReplicateOp, eval::get_constant_value},
    hw::{InstanceOp, ModuleOp, OutputOp, WireOp},
    seq::{ClockType, CompRegOp, FirRegOp, ResetType},
    test_support::{apint, arg, constant, context, int_ty, module},
};

pub(super) fn append(ctx: &Context, body: Ptr<BasicBlock>, op: &impl Op) {
    op.get_operation().insert_at_back(body, ctx);
}

pub(super) fn and(
    ctx: &mut Context,
    body: Ptr<BasicBlock>,
    literals: &[Literal],
    ty: TypeHandle,
) -> Value {
    let op = AndInvOp::new(ctx, literals, ty);
    append(ctx, body, &op);
    op.result(ctx)
}

pub(super) fn finish(ctx: &mut Context, m: &ModuleOp, body: Ptr<BasicBlock>, outs: &[Value]) {
    let out = OutputOp::new(ctx, outs.to_vec());
    append(ctx, body, &out);
    m.declare_numbered_outputs(ctx).unwrap();
}

/// The operands of the block's `hw.output`.
pub(super) fn outputs(ctx: &Context, body: Ptr<BasicBlock>) -> Vec<Value> {
    let last = body.deref(ctx).iter(ctx).last().unwrap();
    last.deref(ctx).operands().collect()
}

fn node(ctx: &Context, v: Value) -> AndInvOp {
    Operation::get_op::<AndInvOp>(v.defining_op().unwrap(), ctx).unwrap()
}

pub(super) fn count_nodes(ctx: &Context, body: Ptr<BasicBlock>) -> usize {
    body.deref(ctx)
        .iter(ctx)
        .filter(|op| Operation::is_op::<AndInvOp>(*op, ctx))
        .count()
}

/// The error of verifying `op`.
fn error(ctx: &Context, op: &impl Op) -> String {
    verify_op(op, ctx).unwrap_err().disp(ctx).to_string()
}

fn assert_contains(text: &str, part: &str) {
    assert!(text.contains(part), "expected '{part}' in: {text}");
}

// ---------------------------------------------------------------------------
// Evaluation and the verifier
// ---------------------------------------------------------------------------

#[test]
fn eval_applies_the_inversions_bitwise() {
    let (a, b) = (apint(4, 0b1100), apint(4, 0b1010));
    let eval = |x, y| eval_and_inv(&[(&a, x), (&b, y)]).unwrap();
    assert_eq!(eval(false, false), apint(4, 0b1000));
    assert_eq!(eval(false, true), apint(4, 0b0100));
    assert_eq!(eval(true, false), apint(4, 0b0010));
    assert_eq!(eval(true, true), apint(4, 0b0001));
    assert_eq!(eval_and_inv(&[(&a, true)]).unwrap(), apint(4, 0b0011));
    assert!(eval_and_inv(&[]).is_err());
    assert!(eval_and_inv(&[(&a, false), (&apint(3, 1), false)]).is_err());
}

#[test]
fn valid_nodes_verify() {
    let mut ctx = context();
    let i8t = int_ty(&ctx, 8);
    let (_m, body) = module(&mut ctx, "t", vec![i8t, i8t, i8t]);
    let v: Vec<Value> = (0..3).map(|i| arg(&ctx, body, i)).collect();
    for n in 1..=3 {
        let literals: Vec<Literal> = v.iter().take(n).map(|v| (*v, n == 2)).collect();
        let op = AndInvOp::new(&mut ctx, &literals, i8t);
        assert!(verify_op(&op, &ctx).is_ok());
        assert_eq!(op.literals(&ctx).unwrap(), literals);
    }
}

#[test]
fn malformed_nodes_are_rejected() {
    let mut ctx = context();
    let (i1, i8t) = (int_ty(&ctx, 1), int_ty(&ctx, 8));
    let clock: TypeHandle = ClockType::get(&ctx).into();
    let reset: TypeHandle = ResetType::get(&ctx).into();
    let (_m, body) = module(&mut ctx, "t", vec![i1, i8t, clock, reset]);
    let v: Vec<Value> = (0..4).map(|i| arg(&ctx, body, i)).collect();
    let (a, b, clk, rst) = (v[0], v[1], v[2], v[3]);

    let none = AndInvOp::new(&mut ctx, &[], i1);
    assert_contains(&error(&ctx, &none), "at least one operand");
    let widths = AndInvOp::new(&mut ctx, &[(a, false), (b, false)], i1);
    assert_contains(&error(&ctx, &widths), "width");
    let result = AndInvOp::new(&mut ctx, &[(a, false)], i8t);
    assert_contains(&error(&ctx, &result), "width");
    let on_clock = AndInvOp::new(&mut ctx, &[(clk, false), (a, false)], clock);
    assert_contains(&error(&ctx, &on_clock), "must be a data type, found clock");
    let on_reset = AndInvOp::new(&mut ctx, &[(rst, true)], reset);
    assert_contains(&error(&ctx, &on_reset), "must be a data type, found reset");
}

#[test]
fn a_bad_inverted_attribute_is_rejected() {
    let mut ctx = context();
    let i1 = int_ty(&ctx, 1);
    let (_m, body) = module(&mut ctx, "t", vec![i1]);
    let a = arg(&ctx, body, 0);
    let op = AndInvOp::new(&mut ctx, &[(a, false), (a, false)], i1);
    op.set_attr_inverted(&ctx, VecAttr::new(vec![Box::new(BoolAttr::new(true))]));
    assert_contains(&error(&ctx, &op), "2 operands but 1 inverted flags");
    let text = StringAttr::from("no".to_string());
    op.set_attr_inverted(
        &ctx,
        VecAttr::new(vec![Box::new(BoolAttr::new(true)), Box::new(text)]),
    );
    assert_contains(&error(&ctx, &op), "only booleans");

    let bare = Operation::new(
        &mut ctx,
        AndInvOp::get_concrete_op_info(),
        vec![i1],
        vec![a],
        vec![],
        0,
    );
    let bare = Operation::get_op::<AndInvOp>(bare, &ctx).unwrap();
    assert_contains(&error(&ctx, &bare), "requires attribute 'inverted'");
}

#[test]
fn a_node_survives_print_and_parse() {
    let mut ctx = context();
    let i4 = int_ty(&ctx, 4);
    let (m, body) = module(&mut ctx, "t", vec![i4, i4]);
    let (a, b) = (arg(&ctx, body, 0), arg(&ctx, body, 1));
    let y = and(&mut ctx, body, &[(a, false), (b, true)], i4);
    finish(&mut ctx, &m, body, &[y]);
    let text = m.get_operation().disp(&ctx).to_string();

    let mut ctx2 = context();
    let stream = state_stream_from_iterator(text.chars(), State::new(&mut ctx2, Source::InMemory));
    let (parsed, _) = spaced(Operation::top_level_parser()).parse(stream).unwrap();
    let parsed = Operation::get_op::<ModuleOp>(parsed, &ctx2).unwrap();
    verify_op(&parsed, &ctx2).unwrap();
    let out = outputs(&ctx2, parsed.get_body(&ctx2));
    assert_eq!(node(&ctx2, out[0]).inverted(&ctx2).unwrap(), [false, true]);
}

/// The fuzz seed is written by hand, so check that it is valid. Otherwise the
/// fuzzer would start from text that never reaches the verifier.
#[test]
fn the_fuzz_seed_is_a_strict_aig() {
    // Read at run time: a published package does not contain `fuzz/`.
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fuzz/seeds/parse_verify/synth_ops.pliron"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let mut ctx = context();
    let stream = state_stream_from_iterator(text.chars(), State::new(&mut ctx, Source::InMemory));
    let (parsed, _) = spaced(Operation::top_level_parser()).parse(stream).unwrap();
    let parsed = Operation::get_op::<ModuleOp>(parsed, &ctx).unwrap();
    check_form(&ctx, &parsed, Form::StrictAig).unwrap();
}

#[test]
fn a_cycle_of_nodes_is_combinational() {
    let mut ctx = context();
    let i1 = int_ty(&ctx, 1);
    let (m, body) = module(&mut ctx, "t", vec![i1]);
    let a = arg(&ctx, body, 0);
    let op = AndInvOp::new(&mut ctx, &[(a, false), (a, true)], i1);
    append(&ctx, body, &op);
    let y = op.result(&ctx);
    Operation::replace_operand(op.get_operation(), &ctx, 0, y);
    finish(&mut ctx, &m, body, &[y]);
    assert_contains(&error(&ctx, &m), "combinational cycle");
    // Canonicalization refuses it too, instead of following it forever.
    assert!(canonicalize_and_inv(&mut ctx, body, Flatten::Yes).is_err());
}

// ---------------------------------------------------------------------------
// Canonicalization
// ---------------------------------------------------------------------------

/// Build outputs from three `i4` inputs, canonicalize, and return the new
/// outputs. The module must still verify and be a fixed point.
fn canonicalized(
    flatten: Flatten,
    build: impl FnOnce(&mut Context, Ptr<BasicBlock>, &[Value], TypeHandle) -> Vec<Value>,
) -> (Context, Ptr<BasicBlock>, Vec<Value>, Vec<Value>) {
    let mut ctx = context();
    let i4 = int_ty(&ctx, 4);
    let (m, body) = module(&mut ctx, "t", vec![i4; 3]);
    let ins: Vec<Value> = (0..3).map(|i| arg(&ctx, body, i)).collect();
    let outs = build(&mut ctx, body, &ins, i4);
    finish(&mut ctx, &m, body, &outs);
    verify_op(&m, &ctx).unwrap();
    canonicalize_and_inv(&mut ctx, body, flatten).unwrap();
    verify_op(&m, &ctx).unwrap();
    assert_eq!(canonicalize_and_inv(&mut ctx, body, flatten).unwrap(), 0);
    let outs = outputs(&ctx, body);
    (ctx, body, ins, outs)
}

#[test]
fn operands_are_sorted_with_their_flags() {
    let (ctx, _, x, y) = canonicalized(Flatten::Yes, |ctx, b, x, ty| {
        vec![and(
            ctx,
            b,
            &[(x[2], true), (x[0], false), (x[1], true)],
            ty,
        )]
    });
    assert_eq!(
        node(&ctx, y[0]).literals(&ctx).unwrap(),
        [(x[0], false), (x[1], true), (x[2], true)]
    );
}

#[test]
fn repeated_and_complementary_operands_fold() {
    let (ctx, body, x, y) = canonicalized(Flatten::Yes, |ctx, b, x, ty| {
        vec![
            and(ctx, b, &[(x[0], false), (x[0], false)], ty),
            and(ctx, b, &[(x[0], false), (x[1], false), (x[0], true)], ty),
            and(ctx, b, &[(x[0], true), (x[0], true)], ty),
        ]
    });
    assert_eq!(y[0], x[0]);
    assert_eq!(get_constant_value(&ctx, y[1]), Some(apint(4, 0)));
    assert_eq!(node(&ctx, y[2]).literals(&ctx).unwrap(), [(x[0], true)]);
    assert_eq!(count_nodes(&ctx, body), 1);
}

#[test]
fn constant_operands_fold() {
    let (ctx, _, x, y) = canonicalized(Flatten::Yes, |ctx, b, x, ty| {
        let zero = constant(ctx, b, 4, 0);
        let ones = constant(ctx, b, 4, 15);
        let c = constant(ctx, b, 4, 0b0110);
        let d = constant(ctx, b, 4, 0b0101);
        vec![
            and(ctx, b, &[(x[0], false), (ones, false)], ty),
            and(ctx, b, &[(zero, true), (x[0], false)], ty),
            and(ctx, b, &[(x[0], false), (zero, false)], ty),
            and(ctx, b, &[(ones, true), (x[0], false)], ty),
            and(ctx, b, &[(zero, true), (ones, false)], ty),
            // 0110 & ~0101 = 0010, placed last.
            and(ctx, b, &[(c, false), (x[1], true), (d, true)], ty),
            and(ctx, b, &[(c, false), (d, false)], ty),
        ]
    });
    assert_eq!((y[0], y[1]), (x[0], x[0]));
    assert_eq!(get_constant_value(&ctx, y[2]), Some(apint(4, 0)));
    assert_eq!(get_constant_value(&ctx, y[3]), Some(apint(4, 0)));
    assert_eq!(get_constant_value(&ctx, y[4]), Some(apint(4, 15)));
    let mixed = node(&ctx, y[5]).literals(&ctx).unwrap();
    assert_eq!(mixed[0], (x[1], true));
    assert_eq!(get_constant_value(&ctx, mixed[1].0), Some(apint(4, 0b0010)));
    assert!(!mixed[1].1 && mixed.len() == 2);
    assert_eq!(get_constant_value(&ctx, y[6]), Some(apint(4, 0b0100)));
}

#[test]
fn inverters_move_onto_edges_and_cancel() {
    let (ctx, body, x, y) = canonicalized(Flatten::Yes, |ctx, b, x, ty| {
        let n = and(ctx, b, &[(x[0], true)], ty);
        let nn = and(ctx, b, &[(n, true)], ty);
        let buffer = and(ctx, b, &[(n, false)], ty);
        vec![nn, and(ctx, b, &[(buffer, true), (x[1], false)], ty)]
    });
    assert_eq!(y[0], x[0]);
    assert_eq!(
        node(&ctx, y[1]).literals(&ctx).unwrap(),
        [(x[0], false), (x[1], false)]
    );
    assert_eq!(count_nodes(&ctx, body), 1);
}

#[test]
fn only_single_use_non_inverted_operands_are_flattened() {
    let three = |x: &[Value]| [(x[0], false), (x[1], false), (x[2], false)];
    let (ctx, body, x, y) = canonicalized(Flatten::Yes, |ctx, b, x, ty| {
        let inner = and(ctx, b, &[(x[0], false), (x[1], false)], ty);
        vec![and(ctx, b, &[(inner, false), (x[2], false)], ty)]
    });
    assert_eq!(node(&ctx, y[0]).literals(&ctx).unwrap(), three(&x));
    assert_eq!(count_nodes(&ctx, body), 1);

    // Used twice: sharing is kept.
    let (ctx, body, _, y) = canonicalized(Flatten::Yes, |ctx, b, x, ty| {
        let inner = and(ctx, b, &[(x[0], false), (x[1], false)], ty);
        vec![and(ctx, b, &[(inner, false), (x[2], false)], ty), inner]
    });
    assert_eq!(node(&ctx, y[0]).literals(&ctx).unwrap().len(), 2);
    assert_eq!(count_nodes(&ctx, body), 2);

    // Inverted: `~(a & b) & c` is not an AND of literals.
    let (ctx, body, _, _) = canonicalized(Flatten::Yes, |ctx, b, x, ty| {
        let inner = and(ctx, b, &[(x[0], false), (x[1], false)], ty);
        vec![and(ctx, b, &[(inner, true), (x[2], false)], ty)]
    });
    assert_eq!(count_nodes(&ctx, body), 2);

    // Not asked for.
    let (ctx, body, _, _) = canonicalized(Flatten::No, |ctx, b, x, ty| {
        let inner = and(ctx, b, &[(x[0], false), (x[1], false)], ty);
        vec![and(ctx, b, &[(inner, false), (x[2], false)], ty)]
    });
    assert_eq!(count_nodes(&ctx, body), 2);
}

#[test]
fn equal_nodes_are_merged_and_unused_nodes_erased() {
    let (ctx, body, _, y) = canonicalized(Flatten::Yes, |ctx, b, x, ty| {
        let p = and(ctx, b, &[(x[0], false), (x[1], true)], ty);
        let q = and(ctx, b, &[(x[1], true), (x[0], false)], ty);
        and(ctx, b, &[(x[2], true), (x[0], false)], ty); // unused
        // Equal only once `p` and `q` are merged.
        vec![
            and(ctx, b, &[(p, true), (x[2], false)], ty),
            and(ctx, b, &[(q, true), (x[2], false)], ty),
        ]
    });
    assert_eq!(y[0], y[1]);
    assert_eq!(count_nodes(&ctx, body), 2);
}

/// A long unused chain goes in one pass. Going forwards would take one pass
/// for each node, which is quadratic.
#[test]
fn an_unused_chain_is_erased_in_one_pass() {
    let mut ctx = context();
    let i1 = int_ty(&ctx, 1);
    let (_m, body) = module(&mut ctx, "t", vec![i1, i1]);
    let (a, b) = (arg(&ctx, body, 0), arg(&ctx, body, 1));
    let mut v = a;
    for _ in 0..50 {
        v = and(&mut ctx, body, &[(v, true), (b, false)], i1);
    }
    let changes = canonicalization::canonicalize_once(&mut ctx, body, Flatten::Yes).unwrap();
    assert_eq!(changes, 50);
    assert_eq!(count_nodes(&ctx, body), 0);
}

/// The values of the outputs for the given input values.
fn evaluate(ctx: &Context, body: Ptr<BasicBlock>, inputs: &[APInt]) -> Vec<APInt> {
    fn value(ctx: &Context, v: Value, known: &mut HashMap<Value, APInt>) -> APInt {
        if let Some(x) = known.get(&v) {
            return x.clone();
        }
        let x = get_constant_value(ctx, v).unwrap_or_else(|| {
            let literals = node(ctx, v).literals(ctx).unwrap();
            let values: Vec<(APInt, bool)> = literals
                .into_iter()
                .map(|(v, inv)| (value(ctx, v, known), inv))
                .collect();
            let refs: Vec<(&APInt, bool)> = values.iter().map(|(v, i)| (v, *i)).collect();
            eval_and_inv(&refs).unwrap()
        });
        known.insert(v, x.clone());
        x
    }
    let args = body.deref(ctx).arguments().collect::<Vec<_>>();
    let mut known = args.into_iter().zip(inputs.iter().cloned()).collect();
    outputs(ctx, body)
        .into_iter()
        .map(|v| value(ctx, v, &mut known))
        .collect()
}

/// Random networks compute the same outputs for every input after
/// canonicalization. The inputs are 2 bits wide, so that constants which are
/// neither 0 nor all ones occur.
#[test]
fn canonicalization_preserves_every_output_of_random_networks() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let cases: Vec<Vec<APInt>> = (0..64u128)
        .map(|i| (0..3).map(|k| apint(2, (i >> (2 * k)) & 3)).collect())
        .collect();
    for round in 0..200 {
        let flatten = [Flatten::Yes, Flatten::No][round % 2];
        let mut ctx = context();
        let i2 = int_ty(&ctx, 2);
        let (m, body) = module(&mut ctx, "t", vec![i2; 3]);
        let mut values: Vec<Value> = (0..3).map(|i| arg(&ctx, body, i)).collect();
        for c in 0..4 {
            values.push(constant(&mut ctx, body, 2, c));
        }
        for _ in 0..12 {
            let literals: Vec<Literal> = (0..=random(3))
                .map(|_| (values[random(values.len())], random(2) == 1))
                .collect();
            values.push(and(&mut ctx, body, &literals, i2));
        }
        let outs = values[values.len() - 4..].to_vec();
        finish(&mut ctx, &m, body, &outs);
        let before: Vec<_> = cases.iter().map(|c| evaluate(&ctx, body, c)).collect();
        let nodes = count_nodes(&ctx, body);

        canonicalize_and_inv(&mut ctx, body, flatten).unwrap();
        verify_op(&m, &ctx).unwrap();
        let after: Vec<_> = cases.iter().map(|c| evaluate(&ctx, body, c)).collect();
        assert_eq!(before, after, "round {round}");
        assert!(count_nodes(&ctx, body) <= nodes);
        assert_eq!(canonicalize_and_inv(&mut ctx, body, flatten).unwrap(), 0);
    }
}

// ---------------------------------------------------------------------------
// Wires
// ---------------------------------------------------------------------------

#[test]
fn wires_are_removed_and_registers_keep_their_names() {
    let mut ctx = context();
    let i1 = int_ty(&ctx, 1);
    let clock: TypeHandle = ClockType::get(&ctx).into();
    let (m, body) = module(&mut ctx, "t", vec![clock, i1]);
    let (clk, a) = (arg(&ctx, body, 0), arg(&ctx, body, 1));
    let q = CompRegOp::new(&mut ctx, clk, a, i1);
    append(&ctx, body, &q);
    let q = q.result(&ctx);
    // The first name that is an identifier wins.
    let mut v = q;
    for name in ["u.state", "state", "alias"] {
        let w = WireOp::new(&mut ctx, name.to_string().into(), v);
        append(&ctx, body, &w);
        v = w.result(&ctx);
    }
    finish(&mut ctx, &m, body, &[v]);
    assert!(!is_synth_form(&ctx, &m));

    assert_eq!(remove_wires(&mut ctx, body).unwrap(), 3);
    assert!(is_strict_aig(&ctx, &m));
    assert_eq!(outputs(&ctx, body), [q]);
    assert_eq!(q.given_name(&ctx).unwrap().to_string(), "state");
}

#[test]
fn a_wire_that_feeds_itself_is_an_error() {
    let mut ctx = context();
    let i1 = int_ty(&ctx, 1);
    let (_m, body) = module(&mut ctx, "t", vec![i1]);
    let a = arg(&ctx, body, 0);
    let w = WireOp::new(&mut ctx, "w".to_string().into(), a);
    append(&ctx, body, &w);
    let v = w.result(&ctx);
    Operation::replace_operand(w.get_operation(), &ctx, 0, v);
    assert!(remove_wires(&mut ctx, body).is_err());
}

// ---------------------------------------------------------------------------
// Forms
// ---------------------------------------------------------------------------

/// Build a module with inputs `(i1, i1, i4, clock, reset)` and check which
/// forms it is in. `reason` is part of the error of the first form it is not
/// in.
fn check_forms(
    expected: Option<Form>,
    reason: &str,
    build: impl FnOnce(&mut Context, Ptr<BasicBlock>, &[Value]) -> Vec<Value>,
) {
    let mut ctx = context();
    let (i1, i4) = (int_ty(&ctx, 1), int_ty(&ctx, 4));
    let clock: TypeHandle = ClockType::get(&ctx).into();
    let reset: TypeHandle = ResetType::get(&ctx).into();
    let (m, body) = module(&mut ctx, "t", vec![i1, i1, i4, clock, reset]);
    let ins: Vec<Value> = (0..5).map(|i| arg(&ctx, body, i)).collect();
    let outs = build(&mut ctx, body, &ins);
    finish(&mut ctx, &m, body, &outs);
    verify_op(&m, &ctx).unwrap();
    let forms = [Form::Synth, Form::BitBlasted, Form::StrictAig];
    for form in forms {
        assert_eq!(
            check_form(&ctx, &m, form).is_ok(),
            expected.is_some_and(|e| form <= e),
            "{form:?}"
        );
    }
    assert_eq!(is_synth_form(&ctx, &m), expected >= Some(Form::Synth));
    assert_eq!(is_bit_blasted(&ctx, &m), expected >= Some(Form::BitBlasted));
    assert_eq!(is_strict_aig(&ctx, &m), expected >= Some(Form::StrictAig));
    if let Some(e) = forms.iter().find_map(|f| check_form(&ctx, &m, *f).err()) {
        assert_contains(&e.disp(&ctx).to_string(), reason);
    }
}

pub(super) fn low_bit(ctx: &mut Context, body: Ptr<BasicBlock>, v: Value) -> Value {
    let ty = pliron::builtin::types::IntegerType::get(
        ctx,
        32,
        pliron::builtin::types::Signedness::Signless,
    );
    let low = pliron::builtin::attributes::IntegerAttr::new(ty, apint(32, 0));
    let i1 = int_ty(ctx, 1);
    let e = ExtractOp::new(ctx, v, low, i1);
    append(ctx, body, &e);
    e.result(ctx)
}

fn concat(ctx: &mut Context, body: Ptr<BasicBlock>, bits: Vec<Value>) -> Value {
    let ty = int_ty(ctx, bits.len() as u32);
    let c = ConcatOp::new(ctx, bits, ty);
    append(ctx, body, &c);
    c.result(ctx)
}

#[test]
fn a_registered_strict_aig_is_in_every_form() {
    check_forms(Some(Form::StrictAig), "", |ctx, b, x| {
        let (i1, i4) = (int_ty(ctx, 1), int_ty(ctx, 4));
        let bit = low_bit(ctx, b, x[2]);
        let n = and(ctx, b, &[(x[0], false), (bit, true)], i1);
        let word = concat(ctx, b, vec![n, n, x[1], bit]);
        let zero = constant(ctx, b, 4, 0);
        let q = FirRegOp::new(
            ctx,
            x[3],
            word,
            x[4],
            zero,
            i4,
            false,
            "active_high".to_string(),
        );
        append(ctx, b, &q);
        let q = q.result(ctx);
        let q0 = low_bit(ctx, b, q);
        let p = CompRegOp::new(ctx, x[3], q0, i1);
        append(ctx, b, &p);
        vec![q, p.result(ctx)]
    });
}

#[test]
fn instances_are_boundaries() {
    check_forms(Some(Form::StrictAig), "", |ctx, b, x| {
        let i4 = int_ty(ctx, 4);
        let word = concat(ctx, b, vec![x[0], x[1], x[0], x[1]]);
        let name: pliron::identifier::Identifier = "child".try_into().unwrap();
        let u = InstanceOp::new(
            ctx,
            "u".to_string().into(),
            name.into(),
            vec![word],
            vec![i4],
        );
        append(ctx, b, &u);
        let out = u.results(ctx)[0];
        vec![low_bit(ctx, b, out)]
    });
}

#[test]
fn wide_nodes_are_not_strict() {
    check_forms(
        Some(Form::BitBlasted),
        "at most two operands",
        |ctx, b, x| {
            let i1 = int_ty(ctx, 1);
            let y = and(ctx, b, &[(x[0], false), (x[1], false), (x[0], true)], i1);
            vec![y]
        },
    );
}

#[test]
fn words_inside_the_network_are_not_bit_blasted() {
    check_forms(Some(Form::Synth), "on i1", |ctx, b, x| {
        let i4 = int_ty(ctx, 4);
        vec![and(ctx, b, &[(x[2], true)], i4)]
    });
    check_forms(Some(Form::Synth), "comb.replicate", |ctx, b, x| {
        let i4 = int_ty(ctx, 4);
        let ty = pliron::builtin::types::IntegerType::get(
            ctx,
            32,
            pliron::builtin::types::Signedness::Signless,
        );
        let four = pliron::builtin::attributes::IntegerAttr::new(ty, apint(32, 4));
        let r = ReplicateOp::new(ctx, x[0], four, i4);
        append(ctx, b, &r);
        vec![r.result(ctx)]
    });
    // Routing that only undoes other routing.
    check_forms(Some(Form::Synth), "comb.concat must feed", |ctx, b, x| {
        let word = concat(ctx, b, vec![x[0], x[1]]);
        vec![low_bit(ctx, b, word)]
    });
    check_forms(Some(Form::Synth), "comb.extract must read", |ctx, b, _| {
        let c = constant(ctx, b, 4, 5);
        vec![low_bit(ctx, b, c)]
    });
}

#[test]
fn other_ops_are_not_synth_form() {
    check_forms(None, "comb.add is not allowed", |ctx, b, x| {
        let i4 = int_ty(ctx, 4);
        let s = AddOp::new(ctx, vec![x[2], x[2]], i4);
        append(ctx, b, &s);
        vec![s.result(ctx)]
    });
    check_forms(None, "hw.wire is not allowed", |ctx, b, x| {
        let w = WireOp::new(ctx, "w".to_string().into(), x[0]);
        append(ctx, b, &w);
        vec![w.result(ctx)]
    });
}

#[test]
fn a_computed_reset_value_is_not_synth_form() {
    check_forms(None, "to be an hw.constant", |ctx, b, x| {
        let i1 = int_ty(ctx, 1);
        let high = "active_high".to_string();
        let q = FirRegOp::new(ctx, x[3], x[0], x[4], x[1], i1, false, high);
        append(ctx, b, &q);
        vec![q.result(ctx)]
    });
}

#[test]
fn a_module_that_does_not_verify_is_in_no_form() {
    let mut ctx = context();
    let i1 = int_ty(&ctx, 1);
    let (m, body) = module(&mut ctx, "t", vec![i1]);
    let bad = AndInvOp::new(&mut ctx, &[], i1);
    append(&ctx, body, &bad);
    let y = bad.result(&ctx);
    finish(&mut ctx, &m, body, &[y]);
    assert!(!is_synth_form(&ctx, &m));
}
