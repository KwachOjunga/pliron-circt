//! Every lowered `comb` op computes what `comb::eval` says it does:
//! exhaustively for small widths, with random values up to 64 bits.

// The widths are fixed and small, so the arithmetic on them cannot overflow.
#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use pliron::{
    basic_block::BasicBlock,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::{Located, Location},
    op::{Op, verify_op},
    operation::Operation,
    r#type::TypeHandle,
    utils::apint::APInt,
    value::Value,
};

use super::*;
use crate::{
    comb::{
        AddOp, AllOp, AndOp, AnyOp, CombFn, MuxOp, NotOp, OrOp, ParityOp, XorOp,
        eval::get_constant_value,
    },
    hw::OutputOp,
    test_support::{apint, arg, context, int_ty, module},
};

/// What one step of a [`Program`] computes.
enum Function {
    Node(Vec<bool>),
    Comb(CombFn),
}

/// The body of a module with one output, decoded once so that it can be
/// evaluated on many inputs.
struct Program {
    constants: Vec<APInt>,
    steps: Vec<(Function, Vec<usize>)>,
    output: usize,
}

impl Program {
    /// Slots are the block arguments, then the constants, then the steps.
    fn new(ctx: &Context, body: Ptr<BasicBlock>) -> Self {
        let mut slots: HashMap<Value, usize> = HashMap::new();
        for a in body.deref(ctx).arguments() {
            slots.insert(a, slots.len());
        }
        let ops: Vec<_> = body.deref(ctx).iter(ctx).collect();
        let mut constants = Vec::new();
        for op in &ops {
            for r in op.deref(ctx).results() {
                if let Some(c) = get_constant_value(ctx, r) {
                    slots.insert(r, slots.len());
                    constants.push(c);
                }
            }
        }
        let mut steps = Vec::new();
        for op in ops {
            let at = |v: Value| slots[&v];
            let args: Vec<usize> = op.deref(ctx).operands().map(at).collect();
            if Operation::is_op::<OutputOp>(op, ctx) {
                return Self {
                    constants,
                    steps,
                    output: args[0],
                };
            }
            let result = op.deref(ctx).get_result(0);
            if slots.contains_key(&result) {
                continue; // a constant
            }
            let function = match Operation::get_op::<AndInvOp>(op, ctx) {
                Some(node) => Function::Node(node.inverted(ctx).unwrap()),
                None => Function::Comb(CombFn::decode(ctx, op).unwrap()),
            };
            steps.push((function, args));
            slots.insert(result, slots.len());
        }
        panic!("no hw.output");
    }

    fn run(&self, inputs: &[APInt]) -> APInt {
        let mut values = inputs.to_vec();
        values.extend(self.constants.iter().cloned());
        for (function, args) in &self.steps {
            let args = args.iter().map(|a| &values[*a]);
            let value = match function {
                Function::Node(flags) => {
                    let literals: Vec<_> = args.zip(flags.iter().copied()).collect();
                    eval_and_inv(&literals)
                }
                Function::Comb(f) => f.apply(&args.collect::<Vec<_>>()),
            };
            values.push(value.unwrap());
        }
        values[self.output].clone()
    }
}

/// Input values to try: all of them if there are at most 2^16, otherwise
/// corner cases and random values.
fn cases(widths: &[u32]) -> Vec<Vec<APInt>> {
    let total: u32 = widths.iter().sum();
    let split = |mut bits: u128| {
        let mut take = |w: &u32| {
            let v = apint(*w as usize, bits & ((1 << w) - 1));
            bits >>= w;
            v
        };
        widths.iter().map(&mut take).collect()
    };
    if total <= 16 {
        return (0..1u128 << total).map(split).collect();
    }
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        u128::from(seed)
    };
    (0..500)
        .map(|i| {
            let value = |w: &u32| {
                let bits = match (i, random()) {
                    (0, _) => 0,
                    (1, _) => u128::MAX,
                    // One bit set, and one bit clear.
                    (2..100, r) => 1 << (r % u128::from(*w)),
                    (100..200, r) => !(1 << (r % u128::from(*w))),
                    (_, r) => r,
                };
                apint(*w as usize, bits)
            };
            widths.iter().map(value).collect()
        })
        .collect()
}

/// Lower a module holding the one op that `build` makes from inputs of
/// `widths`. The nodes, before and after canonicalization, must compute what
/// the op did, and the module must reach synth form.
fn check(
    widths: &[u32],
    out: u32,
    build: impl FnOnce(&mut Context, Vec<Value>, TypeHandle) -> Ptr<Operation>,
) {
    let mut ctx = context();
    let types = widths.iter().map(|w| int_ty(&ctx, *w)).collect();
    let (m, body) = module(&mut ctx, "t", types);
    let inputs = (0..widths.len()).map(|i| arg(&ctx, body, i)).collect();
    let ty = int_ty(&ctx, out);
    let op = build(&mut ctx, inputs, ty);
    op.insert_at_back(body, &ctx);
    let result = op.deref(&ctx).get_result(0);
    let output = OutputOp::new(&mut ctx, vec![result]);
    output.get_operation().insert_at_back(body, &ctx);
    m.declare_numbered_outputs(&ctx).unwrap();
    verify_op(&m, &ctx).unwrap();
    let name = Operation::get_opid(op, &ctx).to_string();
    let reference = Program::new(&ctx, body);

    assert_eq!(lower_comb_bitwise(&mut ctx, body).unwrap(), 1, "{name}");
    check_form(&ctx, &m, Form::Synth).unwrap();
    let lowered = Program::new(&ctx, body);
    canonicalize_and_inv(&mut ctx, body, Flatten::Yes).unwrap();
    check_form(&ctx, &m, Form::Synth).unwrap();
    let canonical = Program::new(&ctx, body);

    for case in cases(widths) {
        let expected = reference.run(&case);
        assert_eq!(lowered.run(&case), expected, "{name} {case:?}");
        assert_eq!(canonical.run(&case), expected, "canonical {name} {case:?}");
    }
}

/// Exhaustive widths, then larger ones that are and are not powers of two.
const WIDTHS: [u32; 13] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 31, 32, 63, 64];

/// Check a variadic bitwise op with one to four operands.
fn check_variadic(build: impl Fn(&mut Context, Vec<Value>, TypeHandle) -> Ptr<Operation>) {
    for w in WIDTHS {
        check(&[w, w], w, &build);
    }
    for w in [1, 4, 40] {
        for operands in [1, 3, 4] {
            check(&vec![w; operands], w, &build);
        }
    }
}

#[test]
fn and_is_preserved() {
    check_variadic(|ctx, v, ty| AndOp::new(ctx, v, ty).get_operation());
}

#[test]
fn or_is_preserved() {
    check_variadic(|ctx, v, ty| OrOp::new(ctx, v, ty).get_operation());
}

#[test]
fn xor_is_preserved() {
    check_variadic(|ctx, v, ty| XorOp::new(ctx, v, ty).get_operation());
}

#[test]
fn mux_is_preserved() {
    for w in WIDTHS {
        check(&[1, w, w], w, |ctx, v, ty| {
            MuxOp::new(ctx, v[0], v[1], v[2], ty).get_operation()
        });
    }
}

#[test]
fn reductions_are_preserved() {
    for w in WIDTHS {
        check(&[w], 1, |ctx, v, ty| {
            AllOp::new(ctx, v[0], ty).get_operation()
        });
        check(&[w], 1, |ctx, v, ty| {
            AnyOp::new(ctx, v[0], ty).get_operation()
        });
        check(&[w], 1, |ctx, v, ty| {
            ParityOp::new(ctx, v[0], ty).get_operation()
        });
    }
}

#[test]
fn not_is_preserved() {
    for w in WIDTHS {
        check(&[w], w, |ctx, v, ty| {
            NotOp::new(ctx, v[0], ty).get_operation()
        });
    }
}

/// Ops that are not bitwise stay, and their operands are rewired. The new ops
/// have the location of the op they replace.
#[test]
fn other_ops_are_left_alone() {
    let mut ctx = context();
    let i4 = int_ty(&ctx, 4);
    let (m, body) = module(&mut ctx, "t", vec![i4, i4]);
    let (a, b) = (arg(&ctx, body, 0), arg(&ctx, body, 1));
    let or = OrOp::new(&mut ctx, vec![a, b], i4).get_operation();
    let loc = Location::Named {
        name: "here".to_string(),
        child_loc: Box::new(Location::Unknown),
    };
    or.deref_mut(&ctx).set_loc(loc.clone());
    or.insert_at_back(body, &ctx);
    let or = or.deref(&ctx).get_result(0);
    let add = AddOp::new(&mut ctx, vec![or, a], i4);
    add.get_operation().insert_at_back(body, &ctx);
    let sum = add.result(&ctx);
    let output = OutputOp::new(&mut ctx, vec![sum]);
    output.get_operation().insert_at_back(body, &ctx);
    m.declare_numbered_outputs(&ctx).unwrap();

    assert_eq!(lower_comb_bitwise(&mut ctx, body).unwrap(), 1);
    verify_op(&m, &ctx).unwrap();
    let new = add.lhs(&ctx).defining_op().unwrap();
    assert!(Operation::is_op::<AndInvOp>(new, &ctx));
    assert_eq!(new.deref(&ctx).loc(), loc);
    // A second run finds nothing to do.
    assert_eq!(lower_comb_bitwise(&mut ctx, body).unwrap(), 0);
    assert!(!is_synth_form(&ctx, &m));
}
