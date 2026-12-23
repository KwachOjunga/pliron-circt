//! Every lowered `comb` op computes what `comb::eval` says it does:
//! exhaustively for widths up to 8, with corner cases and random values up to
//! 64 bits.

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
        AddOp, AllOp, AndOp, AnyOp, CombFn, DivSOp, DivUOp, EvalError, ICmpOp, ICmpPredicate,
        ModSOp, ModUOp, MulOp, MuxOp, NegOp, NotOp, OrOp, ParityOp, ShlOp, ShrSOp, ShrUOp, SubOp,
        XorOp, eval::get_constant_value,
    },
    hw::OutputOp,
    test_support::{apint, arg, constant, context, int_ty, module},
};

/// One bit of a value in 64 test cases, one case for each bit of the word.
type Lanes = u64;

/// What one step of a [`Program`] computes.
enum Function {
    Node(Vec<bool>),
    /// `comb.concat`, `comb.extract` or `comb.replicate`.
    Routing(CombFn),
}

/// The body of a module in synth form with one output, decoded once and
/// evaluated on 64 cases at a time. This is what makes exhaustive checks of
/// large networks cheap.
struct Program {
    constants: Vec<Vec<Lanes>>,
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
                    let bit = |i| {
                        if c.to_u64() >> i & 1 == 1 {
                            Lanes::MAX
                        } else {
                            0
                        }
                    };
                    constants.push((0..c.bw()).map(bit).collect());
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
                None => Function::Routing(CombFn::decode(ctx, op).unwrap()),
            };
            steps.push((function, args));
            slots.insert(result, slots.len());
        }
        panic!("no hw.output");
    }

    /// The bits of the output, lowest first.
    fn run(&self, inputs: Vec<Vec<Lanes>>) -> Vec<Lanes> {
        let mut values = inputs;
        values.extend(self.constants.iter().cloned());
        for (function, args) in &self.steps {
            let first = &values[args[0]];
            let value = match function {
                Function::Node(flags) => (0..first.len())
                    .map(|bit| {
                        args.iter().zip(flags).fold(Lanes::MAX, |acc, (a, inv)| {
                            acc & if *inv {
                                !values[*a][bit]
                            } else {
                                values[*a][bit]
                            }
                        })
                    })
                    .collect(),
                Function::Routing(CombFn::Extract { low_bit, width }) => {
                    first[*low_bit..low_bit + width].to_vec()
                }
                Function::Routing(CombFn::Replicate { count }) => first.repeat(*count),
                // The first operand is the highest.
                Function::Routing(CombFn::Concat) => {
                    args.iter().rev().flat_map(|a| values[*a].clone()).collect()
                }
                Function::Routing(f) => panic!("{f:?} is not in synth form"),
            };
            values.push(value);
        }
        values[self.output].clone()
    }
}

/// Input values to try: all of them if there are at most 2^17, which covers
/// two 8-bit operands and a select bit. Otherwise corner cases and random
/// values.
fn cases(widths: &[u32]) -> Vec<Vec<u64>> {
    let total: u32 = widths.iter().sum();
    let mask = |w: u32| u64::MAX >> (64 - w);
    if total <= 17 {
        let split = |mut bits: u64| {
            let mut take = |w: &u32| {
                let v = bits & mask(*w);
                bits >>= w;
                v
            };
            widths.iter().map(&mut take).collect()
        };
        return (0..1u64 << total).map(split).collect();
    }
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut cases: Vec<Vec<u64>> = (0..2000)
        .map(|_| {
            let mut value = |w: &u32| {
                let (shape, r) = (random() % 5, random());
                let bits = match shape {
                    // One bit set, one bit clear, small, and of any length.
                    0 => 1 << (r % u64::from(*w)),
                    1 => !(1 << (r % u64::from(*w))),
                    2 => r % 70,
                    3 => r >> (random() % 64),
                    _ => r,
                };
                bits & mask(*w)
            };
            widths.iter().map(&mut value).collect()
        })
        .collect();
    // Every combination of the extreme values.
    let corners = |w: u32| [0, 1, mask(w) >> 1, (mask(w) >> 1) + 1, mask(w)];
    let mut corner_cases = vec![Vec::new()];
    for w in widths {
        corner_cases = corner_cases
            .iter()
            .flat_map(|c| {
                corners(*w).map(|v| {
                    let mut c: Vec<u64> = c.clone();
                    c.push(v & mask(*w));
                    c
                })
            })
            .collect();
    }
    cases.extend(corner_cases);
    cases
}

/// Lower a module holding the one op that `build` makes from inputs of
/// `widths`. The nodes, before and after canonicalization, must compute what
/// `comb::eval` says the op does, and the module must reach synth form.
fn check(
    widths: &[u32],
    out: u32,
    build: impl Fn(&mut Context, Vec<Value>, TypeHandle) -> Ptr<Operation>,
) {
    check_with(LowerOptions::default(), widths, out, build);
}

fn check_with(
    options: LowerOptions,
    widths: &[u32],
    out: u32,
    build: impl Fn(&mut Context, Vec<Value>, TypeHandle) -> Ptr<Operation>,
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
    let function = CombFn::decode(&ctx, op).unwrap();
    let expected = |case: &[u64]| {
        let operands: Vec<APInt> = case
            .iter()
            .zip(widths)
            .map(|(v, w)| apint(*w as usize, u128::from(*v)))
            .collect();
        let operands: Vec<&APInt> = operands.iter().collect();
        match function.apply(&operands) {
            Ok(v) => v.to_u64(),
            // Undefined in `comb`. The lowering makes it all ones.
            Err(EvalError::DivisionByZero | EvalError::RemainderByZero) => u64::MAX >> (64 - out),
            Err(e) => panic!("{e}"),
        }
    };

    assert_eq!(lower_comb(&mut ctx, body, options).unwrap(), 1);
    check_form(&ctx, &m, Form::Synth).unwrap();
    let lowered = Program::new(&ctx, body);
    canonicalize_and_inv(&mut ctx, body, Flatten::Yes).unwrap();
    check_form(&ctx, &m, Form::Synth).unwrap();
    let canonical = Program::new(&ctx, body);

    for batch in cases(widths).chunks(64) {
        let inputs: Vec<Vec<Lanes>> = widths
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let lanes = |bit: u32| {
                    let case = |acc, (lane, c): (usize, &Vec<u64>)| acc | (c[i] >> bit & 1) << lane;
                    batch.iter().enumerate().fold(0, case)
                };
                (0..*w).map(lanes).collect()
            })
            .collect();
        let results = [lowered.run(inputs.clone()), canonical.run(inputs)];
        for (lane, case) in batch.iter().enumerate() {
            let expected = expected(case);
            for (program, bits) in ["lowered", "canonical"].iter().zip(&results) {
                let value = |acc, (i, b): (usize, &Lanes)| acc | (b >> lane & 1) << i;
                let found: u64 = bits.iter().enumerate().fold(0, value);
                assert_eq!(
                    found, expected,
                    "{program} {function:?} {widths:?} {options:?} {case:?}"
                );
            }
        }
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
fn shifts_are_preserved() {
    // Shifts have no adder.
    for w in WIDTHS {
        check(&[w, w], w, |ctx, v, ty| {
            ShlOp::new(ctx, v[0], v[1], ty).get_operation()
        });
        check(&[w, w], w, |ctx, v, ty| {
            ShrUOp::new(ctx, v[0], v[1], ty).get_operation()
        });
        check(&[w, w], w, |ctx, v, ty| {
            ShrSOp::new(ctx, v[0], v[1], ty).get_operation()
        });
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

const OPTIONS: [LowerOptions; 4] = [
    LowerOptions {
        adder: Adder::RippleCarry,
        multiplier: Multiplier::Array,
    },
    LowerOptions {
        adder: Adder::KoggeStone,
        multiplier: Multiplier::Array,
    },
    LowerOptions {
        adder: Adder::RippleCarry,
        multiplier: Multiplier::Wallace,
    },
    LowerOptions {
        adder: Adder::KoggeStone,
        multiplier: Multiplier::Wallace,
    },
];

/// For ops whose networks grow with the square of the width. A 64-bit divider
/// of Kogge-Stone adders has 100000 nodes, so it is checked up to 24 bits.
/// Sums and comparisons check that adder up to 64 bits.
fn square_widths(options: LowerOptions) -> Vec<u32> {
    let widest = match options.adder {
        Adder::RippleCarry => 64,
        Adder::KoggeStone => 24,
    };
    (1..=8).chain([13, widest]).collect()
}

/// The options that differ in the adder.
const ADDERS: &[LowerOptions] = OPTIONS.split_at(2).0;

/// Check an op on two words with every one of `options`.
fn check_arithmetic(
    options: &[LowerOptions],
    widths: impl Fn(LowerOptions) -> Vec<u32>,
    build: impl Fn(&mut Context, Vec<Value>, TypeHandle) -> Ptr<Operation>,
) {
    for options in options.iter().copied() {
        for w in widths(options) {
            check_with(options, &[w, w], w, &build);
        }
    }
}

#[test]
fn sums_are_preserved() {
    check_arithmetic(
        ADDERS,
        |_| WIDTHS.to_vec(),
        |ctx, v, ty| AddOp::new(ctx, v, ty).get_operation(),
    );
    check_arithmetic(
        ADDERS,
        |_| WIDTHS.to_vec(),
        |ctx, v, ty| SubOp::new(ctx, v[0], v[1], ty).get_operation(),
    );
    for options in ADDERS.iter().copied() {
        for w in WIDTHS {
            check_with(options, &[w], w, |ctx, v, ty| {
                NegOp::new(ctx, v[0], ty).get_operation()
            });
        }
    }
}

/// Constant operands are folded while the network is built.
#[test]
fn constant_operands_make_smaller_networks() {
    let mut ctx = context();
    let i8t = int_ty(&ctx, 8);
    let (m, body) = module(&mut ctx, "t", vec![i8t]);
    let a = arg(&ctx, body, 0);
    let zero = constant(&mut ctx, body, 8, 0);
    let add = AddOp::new(&mut ctx, vec![a, zero], i8t);
    add.get_operation().insert_at_back(body, &ctx);
    let sum = add.result(&ctx);
    let output = OutputOp::new(&mut ctx, vec![sum]);
    output.get_operation().insert_at_back(body, &ctx);
    m.declare_numbered_outputs(&ctx).unwrap();
    lower_comb(&mut ctx, body, LowerOptions::default()).unwrap();
    verify_op(&m, &ctx).unwrap();
    let nodes = body
        .deref(&ctx)
        .iter(&ctx)
        .filter(|op| Operation::is_op::<AndInvOp>(*op, &ctx))
        .count();
    assert_eq!(nodes, 0);
}

/// The longest path through nodes of one adder, before canonicalization.
fn adder_depth(adder: Adder, width: u32) -> usize {
    let mut ctx = context();
    let ty = int_ty(&ctx, width);
    let (_m, body) = module(&mut ctx, "t", vec![ty, ty]);
    let (a, b) = (arg(&ctx, body, 0), arg(&ctx, body, 1));
    let add = AddOp::new(&mut ctx, vec![a, b], ty);
    add.get_operation().insert_at_back(body, &ctx);
    lower_comb(
        &mut ctx,
        body,
        LowerOptions {
            adder,
            ..Default::default()
        },
    )
    .unwrap();
    let mut depth: HashMap<Value, usize> = HashMap::new();
    for op in body.deref(&ctx).iter(&ctx) {
        let level = |v: Value| depth.get(&v).copied().unwrap_or(0);
        let inputs = op.deref(&ctx).operands().map(level).max().unwrap_or(0);
        let node = usize::from(Operation::is_op::<AndInvOp>(op, &ctx));
        depth.insert(op.deref(&ctx).get_result(0), inputs + node);
    }
    depth.into_values().max().unwrap()
}

/// The options really build different structures.
#[test]
fn a_kogge_stone_adder_has_logarithmic_depth() {
    assert!(adder_depth(Adder::RippleCarry, 64) > 100);
    assert!(adder_depth(Adder::KoggeStone, 64) < 25);
}

fn check_comparisons(predicates: &[ICmpPredicate]) {
    for options in ADDERS.iter().copied() {
        for predicate in predicates {
            for w in WIDTHS {
                check_with(options, &[w, w], 1, |ctx, v, ty| {
                    ICmpOp::new(ctx, *predicate, v[0], v[1], ty).get_operation()
                });
            }
        }
    }
}

#[test]
fn equality_is_preserved() {
    check_comparisons(&[ICmpPredicate::EQ, ICmpPredicate::NE]);
}

#[test]
fn unsigned_orders_are_preserved() {
    use ICmpPredicate::*;
    check_comparisons(&[ULT, ULE, UGT, UGE]);
}

#[test]
fn signed_orders_are_preserved() {
    use ICmpPredicate::*;
    check_comparisons(&[SLT, SLE, SGT, SGE]);
}

#[test]
fn products_are_preserved() {
    check_arithmetic(&OPTIONS, square_widths, |ctx, v, ty| {
        MulOp::new(ctx, v, ty).get_operation()
    });
}

#[test]
fn unsigned_division_is_preserved() {
    check_arithmetic(ADDERS, square_widths, |ctx, v, ty| {
        DivUOp::new(ctx, v[0], v[1], ty).get_operation()
    });
}

#[test]
fn unsigned_remainder_is_preserved() {
    check_arithmetic(ADDERS, square_widths, |ctx, v, ty| {
        ModUOp::new(ctx, v[0], v[1], ty).get_operation()
    });
}

#[test]
fn signed_division_is_preserved() {
    check_arithmetic(ADDERS, square_widths, |ctx, v, ty| {
        DivSOp::new(ctx, v[0], v[1], ty).get_operation()
    });
}

#[test]
fn signed_remainder_is_preserved() {
    check_arithmetic(ADDERS, square_widths, |ctx, v, ty| {
        ModSOp::new(ctx, v[0], v[1], ty).get_operation()
    });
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
