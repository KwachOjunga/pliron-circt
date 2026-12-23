//! The passes that take a module from synth form to a strict AIG: what they
//! compute, the form they reach, and that running them again changes nothing.

// The widths are fixed and small, so the arithmetic on them cannot overflow.
#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::{Located, Location},
    op::{Op, verify_op},
    operation::Operation,
    printable::Printable,
    r#type::Typed,
    value::Value,
};

use super::{
    tests::{and, append, count_nodes, finish, outputs},
    *,
};
use crate::{
    comb::{
        CombFn, ConcatOp, ExtractOp, ReplicateOp, eval::get_constant_value,
        types::get_integer_width,
    },
    hw::{InstanceOp, ModuleOp, OutputOp},
    seq::{ClockType, CompRegOp, FirRegOp, ResetType},
    test_support::{apint, arg, constant, context, int_ty, module},
};

pub(super) struct Rng(pub(super) u64);

impl Rng {
    pub(super) fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 9) % n as u64) as usize
    }
}

fn i32_attr(ctx: &Context, v: u32) -> IntegerAttr {
    let ty = IntegerType::get(ctx, 32, Signedness::Signless);
    IntegerAttr::new(ty, apint(32, u128::from(v)))
}

fn width(ctx: &Context, v: Value) -> u32 {
    get_integer_width(ctx, v.get_type(ctx)).unwrap()
}

/// What each value of the network computes, given the bits of the ports,
/// registers and instances, at most 128 bits wide.
pub(super) struct Evaluator<'a> {
    pub(super) ctx: &'a Context,
    pub(super) known: HashMap<Value, u128>,
}

impl Evaluator<'_> {
    pub(super) fn value(&mut self, v: Value) -> u128 {
        if let Some(x) = self.known.get(&v) {
            return *x;
        }
        let ctx = self.ctx;
        let mask = |w: u32| u128::MAX >> (128 - w);
        let op = v.defining_op().unwrap();
        let x = if let Some(c) = get_constant_value(ctx, v) {
            c.to_u128()
        } else if let Some(node) = Operation::get_op::<AndInvOp>(op, ctx) {
            let literals = node.literals(ctx).unwrap();
            literals
                .into_iter()
                .fold(mask(width(ctx, v)), |acc, (x, inv)| {
                    let x = self.value(x);
                    acc & if inv { !x } else { x }
                })
        } else {
            let operands: Vec<Value> = op.deref(ctx).operands().collect();
            match CombFn::decode(ctx, op).unwrap() {
                CombFn::Extract { low_bit, width } => {
                    self.value(operands[0]) >> low_bit & mask(width as u32)
                }
                CombFn::Replicate { count } => {
                    let (x, w) = (self.value(operands[0]), width(ctx, operands[0]));
                    (0..count as u32).fold(0, |acc, i| acc | x << (i * w))
                }
                CombFn::Concat => operands
                    .iter()
                    .fold(0, |acc, x| acc << width(ctx, *x) | self.value(*x)),
                f => panic!("{f:?} is not in synth form"),
            }
        };
        self.known.insert(v, x);
        x
    }
}

/// The operands of every register, instance and output, in order, when the
/// ports, registers and instances hold values derived from `seed`. This is
/// all that a module in synth form computes in one cycle.
fn step(ctx: &Context, body: Ptr<BasicBlock>, seed: u64) -> Vec<u128> {
    let mut rng = Rng(seed);
    let mut known = HashMap::new();
    let is_int = |v: Value| get_integer_width(ctx, v.get_type(ctx)).is_ok();
    let mut choose = |v: Value| {
        if is_int(v) {
            let bits = (0..width(ctx, v)).fold(0, |acc, _| acc << 1 | rng.below(2) as u128);
            known.insert(v, bits);
        }
    };
    body.deref(ctx).arguments().for_each(&mut choose);
    let ops: Vec<_> = body.deref(ctx).iter(ctx).collect();
    let state = |op: Ptr<Operation>| {
        Operation::is_op::<CompRegOp>(op, ctx)
            || Operation::is_op::<FirRegOp>(op, ctx)
            || Operation::is_op::<InstanceOp>(op, ctx)
    };
    for op in ops.iter().filter(|op| state(**op)) {
        op.deref(ctx).results().for_each(&mut choose);
    }
    let mut e = Evaluator { ctx, known };
    ops.into_iter()
        .filter(|op| state(*op) || Operation::is_op::<OutputOp>(*op, ctx))
        .flat_map(|op| op.deref(ctx).operands().collect::<Vec<_>>())
        .filter(|v| is_int(*v))
        .map(|v| e.value(v))
        .collect()
}

/// A random module in synth form: words of 1 to 70 bits, all the routing ops,
/// constants, two registers, one of which feeds back, and an instance if
/// `instance` is set.
pub(super) fn random_module(
    ctx: &mut Context,
    rng: &mut Rng,
    instance: bool,
) -> (ModuleOp, Ptr<BasicBlock>) {
    const WIDTHS: [u32; 6] = [1, 2, 3, 4, 8, 70];
    let clock = ClockType::get(ctx).into();
    let reset = ResetType::get(ctx).into();
    let inputs = [1, 3, 4, 70].map(|w| int_ty(ctx, w));
    let (m, body) = module(ctx, "t", [&[clock, reset], &inputs[..]].concat());
    let (clock, reset) = (arg(ctx, body, 0), arg(ctx, body, 1));
    let mut values: Vec<Value> = (2..6).map(|i| arg(ctx, body, i)).collect();
    for w in [1, 4, 8] {
        let c = rng.below(1 << w) as u128;
        values.push(constant(ctx, body, w, c));
    }
    // The registers. Their inputs are set at the end, so they come before
    // what they use.
    let t4 = int_ty(ctx, 4);
    let q = CompRegOp::new(ctx, clock, values[2], t4);
    append(ctx, body, &q);
    let zero = constant(ctx, body, 4, 0);
    let p = FirRegOp::new(ctx, clock, values[2], reset, zero, t4, false, "active_high");
    append(ctx, body, &p);
    values.extend([q.result(ctx), p.result(ctx)]);

    for i in 0..25 {
        let pick = |rng: &mut Rng, values: &[Value]| values[rng.below(values.len())];
        let x = pick(rng, &values);
        let w = width(ctx, x);
        let v = match rng.below(6) {
            0 => {
                let low = rng.below(w as usize) as u32;
                let out = 1 + rng.below((w - low) as usize) as u32;
                let (low, ty) = (i32_attr(ctx, low), int_ty(ctx, out));
                let op = ExtractOp::new(ctx, x, low, ty);
                append(ctx, body, &op);
                op.result(ctx)
            }
            1 if w * 3 <= 100 => {
                let (count, ty) = (i32_attr(ctx, 3), int_ty(ctx, w * 3));
                let op = ReplicateOp::new(ctx, x, count, ty);
                append(ctx, body, &op);
                op.result(ctx)
            }
            2 if w <= 30 => {
                let others: Vec<Value> = values
                    .iter()
                    .copied()
                    .filter(|v| width(ctx, *v) <= 30)
                    .collect();
                let parts = vec![x, pick(rng, &others), pick(rng, &others)];
                let total = parts.iter().map(|v| width(ctx, *v)).sum();
                let ty = int_ty(ctx, total);
                let op = ConcatOp::new(ctx, parts, ty);
                append(ctx, body, &op);
                op.result(ctx)
            }
            3 if i == 12 && instance => {
                let name: pliron::identifier::Identifier = "child".try_into().unwrap();
                let ty = int_ty(ctx, 4);
                let op =
                    InstanceOp::new(ctx, "u".to_string().into(), name.into(), vec![x], vec![ty]);
                append(ctx, body, &op);
                op.results(ctx)[0]
            }
            _ => {
                // Prefer the widths that many values have.
                let same: Vec<Value> = values
                    .iter()
                    .copied()
                    .filter(|v| width(ctx, *v) == w)
                    .collect();
                let literals: Vec<Literal> = (0..=rng.below(6))
                    .map(|_| (pick(rng, &same), rng.below(2) == 1))
                    .collect();
                let ty = int_ty(ctx, w);
                and(ctx, body, &literals, ty)
            }
        };
        values.push(v);
    }
    let fours: Vec<Value> = values
        .iter()
        .copied()
        .filter(|v| width(ctx, *v) == 4)
        .collect();
    let next = fours[rng.below(fours.len())];
    Operation::replace_operand(q.get_operation(), ctx, 1, next);
    let next = fours[fours.len() - 1];
    Operation::replace_operand(p.get_operation(), ctx, 1, next);
    let mut outs: Vec<Value> = values[values.len() - 6..].to_vec();
    outs.push(values[WIDTHS.len() % values.len()]);
    outs.push(outs[0]);
    finish(ctx, &m, body, &outs);
    verify_op(&m, ctx).unwrap();
    check_form(ctx, &m, Form::Synth).unwrap();
    (m, body)
}

/// Run `pass` on random modules. It must keep every output, register input
/// and instance input, reach `form`, and do nothing the second time.
fn check_pass(form: Form, pass: impl Fn(&mut Context, Ptr<BasicBlock>) -> usize) {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for round in 0..100 {
        let mut ctx = context();
        let (m, body) = random_module(&mut ctx, &mut rng, true);
        let steps = |ctx: &Context| -> Vec<Vec<u128>> {
            (1..12u64)
                .map(|i| step(ctx, body, i.wrapping_mul(0xA076_1D64_78BD_642F)))
                .collect()
        };
        let before = steps(&ctx);
        pass(&mut ctx, body);
        verify_op(&m, &ctx).unwrap_or_else(|e| panic!("round {round}: {}", e.disp(&ctx)));
        check_form(&ctx, &m, form).unwrap_or_else(|e| panic!("round {round}: {}", e.disp(&ctx)));
        assert_eq!(before, steps(&ctx), "round {round}");

        let text = m.get_operation().disp(&ctx).to_string();
        assert_eq!(pass(&mut ctx, body), 0, "round {round}");
        assert_eq!(
            text,
            m.get_operation().disp(&ctx).to_string(),
            "round {round}"
        );
    }
}

#[test]
fn bit_blasting_preserves_random_modules() {
    check_pass(Form::BitBlasted, |ctx, body| bit_blast(ctx, body).unwrap());
}

/// `y = ~a` on 4 bits is four inverters between four extracts and a concat.
#[test]
fn a_word_becomes_bits() {
    let mut ctx = context();
    let i4 = int_ty(&ctx, 4);
    let (m, body) = module(&mut ctx, "t", vec![i4]);
    let a = arg(&ctx, body, 0);
    let y = and(&mut ctx, body, &[(a, true)], i4);
    let loc = Location::Named {
        name: "here".to_string(),
        child_loc: Box::new(Location::Unknown),
    };
    let op = y.defining_op().unwrap();
    op.deref_mut(&ctx).set_loc(loc.clone());
    finish(&mut ctx, &m, body, &[y, y]);
    assert_eq!(bit_blast(&mut ctx, body).unwrap(), 2); // the node and a constant
    assert_eq!(count_nodes(&ctx, body), 4);
    // 4 extracts, 4 nodes, one concat for both outputs, and the output.
    assert_eq!(body.deref(&ctx).iter(&ctx).count(), 10);
    let outs = outputs(&ctx, body);
    assert_eq!(outs[0], outs[1]);
    for op in body.deref(&ctx).iter(&ctx) {
        if Operation::is_op::<AndInvOp>(op, &ctx) {
            assert_eq!(op.deref(&ctx).loc(), loc);
        }
    }
}

/// Routing that only moves bits leaves no node and no routing between nodes.
#[test]
fn routing_is_followed_through_constants() {
    let mut ctx = context();
    let (i1, i8) = (int_ty(&ctx, 1), int_ty(&ctx, 8));
    let (m, body) = module(&mut ctx, "t", vec![i1]);
    let a = arg(&ctx, body, 0);
    let c = constant(&mut ctx, body, 7, 0b010_0000);
    let word = ConcatOp::new(&mut ctx, vec![c, a], i8);
    append(&ctx, body, &word);
    let word = word.result(&ctx);
    let mut outs = Vec::new();
    for bit in [0, 6, 7] {
        let low = i32_attr(&ctx, bit);
        let op = ExtractOp::new(&mut ctx, word, low, i1);
        append(&ctx, body, &op);
        outs.push(op.result(&ctx));
    }
    finish(&mut ctx, &m, body, &outs);
    bit_blast(&mut ctx, body).unwrap();
    let outs = outputs(&ctx, body);
    assert_eq!(outs[0], a);
    let bit = |v| get_constant_value(&ctx, v).unwrap().to_u64();
    assert_eq!((bit(outs[1]), bit(outs[2])), (1, 0));
    // Two constants and the output.
    assert_eq!(body.deref(&ctx).iter(&ctx).count(), 3);
}

#[test]
fn a_module_that_is_not_in_synth_form_is_an_error() {
    let mut ctx = context();
    let i4 = int_ty(&ctx, 4);
    let (m, body) = module(&mut ctx, "t", vec![i4]);
    let a = arg(&ctx, body, 0);
    let sum = crate::comb::AddOp::new(&mut ctx, vec![a, a], i4);
    append(&ctx, body, &sum);
    let sum = sum.result(&ctx);
    finish(&mut ctx, &m, body, &[sum]);
    let e = bit_blast(&mut ctx, body).unwrap_err();
    assert!(e.disp(&ctx).to_string().contains("must be lowered first"));
}

#[test]
fn strict_aigs_preserve_random_modules() {
    check_pass(Form::StrictAig, |ctx, body| {
        let changes = lower_to_strict_aig(ctx, body).unwrap();
        // No duplicate, and no constant operand, unused op or buffer chain.
        let mut seen = std::collections::HashSet::new();
        for op in body.deref(ctx).iter(ctx) {
            let boundary = Operation::is_op::<OutputOp>(op, ctx)
                || Operation::is_op::<InstanceOp>(op, ctx)
                || Operation::is_op::<CompRegOp>(op, ctx)
                || Operation::is_op::<FirRegOp>(op, ctx);
            assert!(boundary || op.deref(ctx).get_result(0).is_used(ctx));
            if let Some(node) = Operation::get_op::<AndInvOp>(op, ctx) {
                let literals = node.literals(ctx).unwrap();
                assert!(
                    literals
                        .iter()
                        .all(|(v, _)| get_constant_value(ctx, *v).is_none())
                );
                assert!(seen.insert(literals), "two equal nodes");
            }
        }
        changes
    });
}

/// Splitting alone works on words, and on nodes that come before their
/// operands.
#[test]
fn splitting_keeps_words() {
    let mut rng = Rng(7);
    for _ in 0..40 {
        let mut ctx = context();
        let (m, body) = random_module(&mut ctx, &mut rng, true);
        let nodes: Vec<_> = body.deref(&ctx).iter(&ctx).collect();
        for op in nodes {
            if Operation::is_op::<AndInvOp>(op, &ctx) && rng.below(2) == 0 {
                op.unlink(&ctx);
                op.insert_at_front(body, &ctx);
            }
        }
        verify_op(&m, &ctx).unwrap();
        let before: Vec<_> = (1..8).map(|i| step(&ctx, body, i * 77)).collect();
        split_and_inv(&mut ctx, body).unwrap();
        verify_op(&m, &ctx).unwrap();
        let after: Vec<_> = (1..8).map(|i| step(&ctx, body, i * 77)).collect();
        assert_eq!(before, after);
        assert_eq!(split_and_inv(&mut ctx, body).unwrap(), 0);
        for op in body.deref(&ctx).iter(&ctx) {
            assert!(
                !Operation::is_op::<AndInvOp>(op, &ctx) || op.deref(&ctx).get_num_operands() <= 2
            );
        }
    }
}

/// The most nodes with two operands on a path to `v`.
fn depth(ctx: &Context, v: Value) -> usize {
    let node = v
        .defining_op()
        .and_then(|op| Operation::get_op::<AndInvOp>(op, ctx));
    let Some(node) = node else {
        return 0;
    };
    let literals = node.literals(ctx).unwrap();
    let below = literals.iter().map(|(v, _)| depth(ctx, *v)).max();
    below.unwrap() + usize::from(literals.len() == 2)
}

#[test]
fn trees_are_as_shallow_as_possible() {
    let mut ctx = context();
    let i1 = int_ty(&ctx, 1);
    for n in 3..=17 {
        let (m, body) = module(&mut ctx, "t", vec![i1; n]);
        let inputs: Vec<Literal> = (0..n).map(|i| (arg(&ctx, body, i), i % 3 == 0)).collect();
        let y = and(&mut ctx, body, &inputs, i1);
        finish(&mut ctx, &m, body, &[y]);
        lower_to_strict_aig(&mut ctx, body).unwrap();
        let log = n.next_power_of_two().trailing_zeros() as usize;
        assert_eq!(depth(&ctx, outputs(&ctx, body)[0]), log, "{n} operands");
        assert_eq!(count_nodes(&ctx, body), n - 1);
    }

    // `late` is 3 nodes deep, and there are 4 early operands. Used last, it
    // needs one more node; in a balanced tree it would need two or three.
    let (m, body) = module(&mut ctx, "t", vec![i1; 8]);
    let x: Vec<Value> = (0..8).map(|i| arg(&ctx, body, i)).collect();
    let mut late = x[0];
    for v in &x[1..4] {
        late = and(&mut ctx, body, &[(late, true), (*v, false)], i1);
    }
    let literals: Vec<Literal> = [late].iter().chain(&x[4..]).map(|v| (*v, true)).collect();
    let y = and(&mut ctx, body, &literals, i1);
    finish(&mut ctx, &m, body, &[y]);
    lower_to_strict_aig(&mut ctx, body).unwrap();
    assert_eq!(depth(&ctx, outputs(&ctx, body)[0]), 4);
}
