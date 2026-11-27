//! Differential tests: `comb::eval` against an independent reference model.
//!
//! The reference model below is written directly from the documented `comb`
//! semantics (`docs/comb_dialect.md`) using plain `u128`/`i128` arithmetic,
//! so it shares no code with `eval.rs` or pliron's `APInt`. Every evaluator is
//! checked on many generated inputs across many widths, with extra weight on
//! edge values (0, 1, all-ones, the sign bit, the most negative value).
//!
//! A single wrong case anywhere fails the test with the op, width and inputs.
//! This style catches bugs that hand-written examples miss, e.g. an evaluator
//! that always returns 0 (audit C7) or mishandles shift amounts that do not
//! fit in a machine word (audit C8).

use super::eval::*;
use super::ops::ICmpPredicate;
use crate::test_support::{apint, constant, context, int_ty, module};
use pliron::{op::Op, utils::apint::APInt};

// -----------------------------------------------------------------------------
// Reference model (widths 1..=128, values held zero-extended in a u128)
// -----------------------------------------------------------------------------

fn mask(w: u32) -> u128 {
    if w == 128 {
        u128::MAX
    } else {
        (1u128 << w) - 1
    }
}

fn sext(v: u128, w: u32) -> i128 {
    let shift = 128 - w;
    ((v << shift) as i128) >> shift
}

fn sign_bit(v: u128, w: u32) -> bool {
    (v >> (w - 1)) & 1 == 1
}

fn ref_shl(a: u128, b: u128, w: u32) -> u128 {
    if b >= w as u128 {
        0
    } else {
        (a << b) & mask(w)
    }
}

fn ref_shru(a: u128, b: u128, w: u32) -> u128 {
    if b >= w as u128 { 0 } else { a >> b }
}

fn ref_shrs(a: u128, b: u128, w: u32) -> u128 {
    if b >= w as u128 {
        if sign_bit(a, w) { mask(w) } else { 0 }
    } else {
        (sext(a, w) >> b) as u128 & mask(w)
    }
}

fn ref_icmp(p: ICmpPredicate, a: u128, b: u128, w: u32) -> bool {
    let (sa, sb) = (sext(a, w), sext(b, w));
    match p {
        ICmpPredicate::EQ => a == b,
        ICmpPredicate::NE => a != b,
        ICmpPredicate::ULT => a < b,
        ICmpPredicate::ULE => a <= b,
        ICmpPredicate::UGT => a > b,
        ICmpPredicate::UGE => a >= b,
        ICmpPredicate::SLT => sa < sb,
        ICmpPredicate::SLE => sa <= sb,
        ICmpPredicate::SGT => sa > sb,
        ICmpPredicate::SGE => sa >= sb,
    }
}

// -----------------------------------------------------------------------------
// Deterministic input generation (no external dependencies)
// -----------------------------------------------------------------------------

/// xorshift64* — small, fast, and reproducible across runs and platforms.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u128) -> u128 {
        self.value_u128() % n
    }

    fn value_u128(&mut self) -> u128 {
        ((self.next() as u128) << 64) | self.next() as u128
    }

    /// A `w`-bit value, biased toward the edges where bugs live.
    fn value(&mut self, w: u32) -> u128 {
        let m = mask(w);
        let edge = 1u128 << (w - 1);
        match self.next() % 8 {
            0 => 0,
            1 => 1 & m,
            2 => m,
            3 => edge,     // most negative signed value
            4 => edge - 1, // most positive signed value
            _ => self.value_u128() & m,
        }
    }
}

/// Widths exercised: every width up to 64, plus representative wide widths.
fn widths() -> impl Iterator<Item = u32> {
    (1..=64).chain([65, 96, 127, 128])
}

const CASES_PER_WIDTH: usize = 64;

fn check(label: &str, w: u32, inputs: &[u128], got: &APInt, want: u128, want_w: u32) {
    assert_eq!(
        (got.bw(), got.to_u128()),
        (want_w as usize, want),
        "{label} at width {w} with inputs {inputs:#x?}: got {:#x} (bw {}), want {want:#x} (bw {want_w})",
        got.to_u128(),
        got.bw(),
    );
}

// -----------------------------------------------------------------------------
// Tests
// -----------------------------------------------------------------------------

#[test]
fn arithmetic_matches_reference() {
    let mut rng = Rng(0x00C0_FFEE);
    for w in widths() {
        let m = mask(w);
        for _ in 0..CASES_PER_WIDTH {
            let (a, b) = (rng.value(w), rng.value(w));
            let (x, y) = (apint(w as usize, a), apint(w as usize, b));
            let ins = [a, b];
            check(
                "add",
                w,
                &ins,
                &eval_add(&x, &y).unwrap(),
                a.wrapping_add(b) & m,
                w,
            );
            check(
                "sub",
                w,
                &ins,
                &eval_sub(&x, &y).unwrap(),
                a.wrapping_sub(b) & m,
                w,
            );
            check(
                "mul",
                w,
                &ins,
                &eval_mul(&x, &y).unwrap(),
                a.wrapping_mul(b) & m,
                w,
            );
            check("neg", w, &ins, &eval_neg(&x), 0u128.wrapping_sub(a) & m, w);

            if b == 0 {
                assert_eq!(eval_divu(&x, &y), Err(EvalError::DivisionByZero));
                assert_eq!(eval_divs(&x, &y), Err(EvalError::DivisionByZero));
                assert_eq!(eval_modu(&x, &y), Err(EvalError::RemainderByZero));
                assert_eq!(eval_mods(&x, &y), Err(EvalError::RemainderByZero));
                continue;
            }
            let (sa, sb) = (sext(a, w), sext(b, w));
            check("divu", w, &ins, &eval_divu(&x, &y).unwrap(), a / b, w);
            check("modu", w, &ins, &eval_modu(&x, &y).unwrap(), a % b, w);
            // Signed division truncates toward zero; MIN / -1 wraps to MIN.
            check(
                "divs",
                w,
                &ins,
                &eval_divs(&x, &y).unwrap(),
                sa.wrapping_div(sb) as u128 & m,
                w,
            );
            // Signed remainder takes the sign of the dividend.
            check(
                "mods",
                w,
                &ins,
                &eval_mods(&x, &y).unwrap(),
                sa.wrapping_rem(sb) as u128 & m,
                w,
            );
        }
    }
}

#[test]
fn bitwise_and_reductions_match_reference() {
    let mut rng = Rng(0xB17_5EED);
    for w in widths() {
        let m = mask(w);
        for _ in 0..CASES_PER_WIDTH {
            let (a, b, c) = (rng.value(w), rng.value(w), rng.value(w));
            let (x, y, z) = (
                apint(w as usize, a),
                apint(w as usize, b),
                apint(w as usize, c),
            );
            let ins = [a, b, c];
            check(
                "and",
                w,
                &ins,
                &eval_and(&[&x, &y, &z]).unwrap(),
                a & b & c,
                w,
            );
            check(
                "or",
                w,
                &ins,
                &eval_or(&[&x, &y, &z]).unwrap(),
                a | b | c,
                w,
            );
            check(
                "xor",
                w,
                &ins,
                &eval_xor(&[&x, &y, &z]).unwrap(),
                a ^ b ^ c,
                w,
            );
            check("and/1", w, &ins, &eval_and(&[&x]).unwrap(), a, w);
            check("not", w, &ins, &eval_not(&x), !a & m, w);
            check("any", w, &ins, &eval_any(&x), (a != 0) as u128, 1);
            check("all", w, &ins, &eval_all(&x), (a == m) as u128, 1);
            check(
                "parity",
                w,
                &ins,
                &eval_parity(&x),
                (a.count_ones() % 2) as u128,
                1,
            );
        }
    }
    assert_eq!(eval_and(&[]), Err(EvalError::EmptyOperands));
}

#[test]
fn comparisons_and_mux_match_reference() {
    use ICmpPredicate::*;
    let preds = [EQ, NE, SLT, SLE, SGT, SGE, ULT, ULE, UGT, UGE];
    let mut rng = Rng(0x1C_0FFE);
    for w in widths() {
        for _ in 0..CASES_PER_WIDTH {
            let (a, b) = (rng.value(w), rng.value(w));
            let (x, y) = (apint(w as usize, a), apint(w as usize, b));
            for p in preds {
                let label = format!("icmp {}", p.as_str());
                check(
                    &label,
                    w,
                    &[a, b],
                    &eval_icmp(p, &x, &y).unwrap(),
                    ref_icmp(p, a, b, w) as u128,
                    1,
                );
            }
            for cond in [0u128, 1] {
                let got = eval_mux(&apint(1, cond), &x, &y).unwrap();
                check(
                    "mux",
                    w,
                    &[cond, a, b],
                    &got,
                    if cond == 1 { a } else { b },
                    w,
                );
            }
        }
    }
}

#[test]
fn shifts_match_reference_for_amounts_near_the_width() {
    // Amounts in [0, 2w] cover in-range shifts and the ">= width" rule.
    let mut rng = Rng(0x5_41F7);
    for w in widths() {
        for _ in 0..CASES_PER_WIDTH {
            let a = rng.value(w);
            let b = rng.below(2 * w as u128 + 1) & mask(w);
            let (x, y) = (apint(w as usize, a), apint(w as usize, b));
            check(
                "shl",
                w,
                &[a, b],
                &eval_shl(&x, &y).unwrap(),
                ref_shl(a, b, w),
                w,
            );
            check(
                "shru",
                w,
                &[a, b],
                &eval_shru(&x, &y).unwrap(),
                ref_shru(a, b, w),
                w,
            );
            check(
                "shrs",
                w,
                &[a, b],
                &eval_shrs(&x, &y).unwrap(),
                ref_shrs(a, b, w),
                w,
            );
        }
    }
}

#[test]
#[ignore = "known bug C8 (docs/soundness_audit.md): APInt shifts read the amount with to_usize(), so amounts >= 2^64 wrap and widths > 64 shift by the wrong amount"]
fn shifts_match_reference_for_amounts_beyond_a_machine_word() {
    let mut rng = Rng(0x5_41F8);
    for w in [65, 96, 127, 128] {
        for _ in 0..CASES_PER_WIDTH {
            let a = rng.value(w);
            // Always >= 2^64 >= w, but with low 64 bits < w: a 64-bit truncation
            // of this amount looks like a valid in-range shift, which is the
            // case a naive implementation gets wrong.
            let high = 1 + rng.below(mask(w - 64));
            let b = ((high << 64) | rng.below(w as u128)) & mask(w);
            let (x, y) = (apint(w as usize, a), apint(w as usize, b));
            check(
                "shl",
                w,
                &[a, b],
                &eval_shl(&x, &y).unwrap(),
                ref_shl(a, b, w),
                w,
            );
            check(
                "shru",
                w,
                &[a, b],
                &eval_shru(&x, &y).unwrap(),
                ref_shru(a, b, w),
                w,
            );
            check(
                "shrs",
                w,
                &[a, b],
                &eval_shrs(&x, &y).unwrap(),
                ref_shrs(a, b, w),
                w,
            );
        }
    }
}

#[test]
#[ignore = "known bug C7 (docs/soundness_audit.md): concat/extract/replicate round-trip through Awi::to_string and silently return 0"]
fn bit_structure_ops_match_reference() {
    let mut rng = Rng(0xC0_CA7);
    for wa in 1..=32u32 {
        for _ in 0..8 {
            let wb = 1 + rng.below(32) as u32;
            let (a, b) = (rng.value(wa), rng.value(wb));
            let got = eval_concat(&[&apint(wa as usize, a), &apint(wb as usize, b)]).unwrap();
            check("concat", wa, &[a, b], &got, (a << wb) | b, wa + wb);

            let low = rng.below(wa as u128) as u32;
            let width = 1 + rng.below((wa - low) as u128) as u32;
            let got = eval_extract(&apint(wa as usize, a), low as usize, width as usize).unwrap();
            check(
                "extract",
                wa,
                &[a, low as u128],
                &got,
                (a >> low) & mask(width),
                width,
            );

            let count = 1 + rng.below(4) as u32;
            let want = (0..count).fold(0u128, |acc, _| (acc << wa) | a);
            let got = eval_replicate(&apint(wa as usize, a), count as usize).unwrap();
            check("replicate", wa, &[a, count as u128], &got, want, wa * count);
        }
    }
}

// -----------------------------------------------------------------------------
// End-to-end: fold_comb_op on real IR
// -----------------------------------------------------------------------------

#[test]
fn fold_dispatches_comb_ops() {
    // Guards against dispatching on `OpId.name` alone (audit C1), which made
    // every fold return `UnsupportedOperation`.
    let mut ctx = context();
    let i8t = int_ty(&ctx, 8);
    let (_m, body) = module(&mut ctx, "m", vec![]);
    let a = constant(&mut ctx, body, 8, 200);
    let b = constant(&mut ctx, body, 8, 100);
    let add = super::ops::AddOp::new(&mut ctx, vec![a, b], i8t);
    add.get_operation().insert_at_back(body, &ctx);
    let folded = fold_comb_op(&ctx, add.get_operation()).expect("supported");
    assert_eq!(folded.map(|v| v.to_u64()), Some(44)); // 300 mod 256

    let zero = constant(&mut ctx, body, 8, 0);
    let div = super::ops::DivUOp::new(&mut ctx, a, zero, i8t);
    div.get_operation().insert_at_back(body, &ctx);
    assert_eq!(
        fold_comb_op(&ctx, div.get_operation()),
        Ok(None),
        "x / 0 must not fold"
    );
}

#[test]
#[ignore = "known bug C7 (docs/soundness_audit.md): folding comb.concat returns 0"]
fn fold_concat_on_real_ir() {
    let mut ctx = context();
    let i8t = int_ty(&ctx, 8);
    let (_m, body) = module(&mut ctx, "m", vec![]);
    let hi = constant(&mut ctx, body, 4, 0x1);
    let lo = constant(&mut ctx, body, 4, 0x2);
    let cat = super::ops::ConcatOp::new(&mut ctx, vec![hi, lo], i8t);
    cat.get_operation().insert_at_back(body, &ctx);
    let folded = fold_comb_op(&ctx, cat.get_operation()).expect("supported");
    assert_eq!(folded.map(|v| v.to_u64()), Some(0x12));
}
