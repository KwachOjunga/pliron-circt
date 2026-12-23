//! Verifier totality: `verify_op` must never panic, whatever the IR shape.
//!
//! Text that the parser accepts can carry any operand count, result count,
//! region count and attribute set. A verifier that panics on such input
//! crashes the compiler instead of producing a diagnostic (audit H1).
//!
//! This test builds every registered operation in a grid of malformed shapes
//! (0..=5 operands of several types, 0..=2 results, 0..=1 regions, no
//! attributes) and runs `verify_op` under `catch_unwind`.
//!
//! It is a *ratchet*: [`KNOWN_PANICKING_OPS`] lists the ops that panic today.
//! - An op that panics but is not listed fails the test (new regression).
//! - A listed op that no longer panics also fails the test, so the list only
//!   ever shrinks: remove the entry once its verifier is fixed.
//!
//! When adding a new operation to any dialect, add it to [`all_ops`].

use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind},
};

use pliron::{
    basic_block::BasicBlock,
    builtin::types::{IntegerType, Signedness},
    context::{Context, Ptr},
    op::{Op, verify_op},
    operation::Operation,
    r#type::TypeHandle,
    value::Value,
};
use pliron_circt::{comb, hw, netlist, register_all, seq, sv, synth};

/// Ops whose verifier currently panics on some malformed shape.
/// See audit finding H1 in `docs/soundness_audit.md`. Shrink, never grow.
const KNOWN_PANICKING_OPS: &[&str] = &[
    // Empty since audit finding H1 was fixed: every verifier returns an error.
];

type Builder = fn(&mut Context, Vec<Value>, Vec<TypeHandle>, usize) -> Ptr<Operation>;

macro_rules! ops {
    ($($path:path),* $(,)?) => {
        vec![$((
            stringify!($path),
            (|ctx: &mut Context, opds: Vec<Value>, res: Vec<TypeHandle>, regions: usize| {
                Operation::new(ctx, <$path>::get_concrete_op_info(), res, opds, vec![], regions)
            }) as Builder,
        )),*]
    };
}

/// Every operation in every dialect. Keep in sync with each `register()`.
fn all_ops() -> Vec<(&'static str, Builder)> {
    ops![
        // hw
        hw::ModuleOp,
        hw::ExternModuleOp,
        hw::OutputOp,
        hw::ConstantOp,
        hw::InstanceOp,
        hw::WireOp,
        hw::BitcastOp,
        hw::ConcatOp,
        hw::SliceOp,
        hw::ArrayCreateOp,
        hw::ArrayGetOp,
        hw::ArraySliceOp,
        hw::ArrayConcatOp,
        hw::ArrayInjectOp,
        hw::StructCreateOp,
        hw::StructExtractOp,
        hw::StructInjectOp,
        hw::StructExplodeOp,
        hw::TypeDeclOp,
        hw::UnionCreateOp,
        hw::UnionExtractOp,
        hw::ParamDeclOp,
        hw::ParamValueOp,
        hw::HierPathOp,
        // comb
        comb::AddOp,
        comb::SubOp,
        comb::MulOp,
        comb::DivUOp,
        comb::DivSOp,
        comb::ModUOp,
        comb::ModSOp,
        comb::ShlOp,
        comb::ShrUOp,
        comb::ShrSOp,
        comb::AndOp,
        comb::OrOp,
        comb::XorOp,
        comb::NotOp,
        comb::NegOp,
        comb::AnyOp,
        comb::AllOp,
        comb::MuxOp,
        comb::ICmpOp,
        comb::ConcatOp,
        comb::ExtractOp,
        comb::ReplicateOp,
        comb::ParityOp,
        // seq
        seq::CompRegOp,
        seq::FirRegOp,
        seq::ClockGateOp,
        seq::FromResetOp,
        seq::ToResetOp,
        seq::HLMemOp,
        seq::HLMemReadOp,
        seq::HLMemWriteOp,
        // synth
        synth::AndInvOp,
        // netlist
        netlist::LibraryOp,
        netlist::CellDefOp,
        netlist::YieldOp,
        netlist::CellOp,
        netlist::TieOp,
        // sv
        sv::LogicDeclOp,
        sv::WireDeclOp,
        sv::RegDeclOp,
        sv::AlwaysCombOp,
        sv::InstanceOp,
        sv::MemDeclOp,
        sv::MemReadOp,
        sv::MemWriteOp,
        sv::AssignOp,
        sv::AlwaysFfOp,
        sv::AlwaysFfNoResetOp,
        sv::BinaryExprOp,
        sv::UnaryExprOp,
        sv::MuxExprOp,
        sv::ConcatExprOp,
        sv::SliceExprOp,
        sv::IndexExprOp,
        sv::ConstantExprOp,
        sv::BpaOp,
        sv::NbaOp,
        sv::CaseOp,
    ]
}

/// A module whose arguments supply one value of each interesting type.
fn fixture(ctx: &mut Context) -> (Ptr<BasicBlock>, Vec<TypeHandle>) {
    let i1: TypeHandle = IntegerType::get(ctx, 1, Signedness::Signless).into();
    let i8: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let clock: TypeHandle = seq::ClockType::get(ctx).into();
    let reset: TypeHandle = seq::ResetType::get(ctx).into();
    let memory: TypeHandle = seq::MemoryType::get(ctx, 4, i8).into();
    let types = vec![i1, i8, clock, reset, memory];
    let names: Vec<String> = (0..types.len()).map(|i| format!("in{i}")).collect();
    let ports: Vec<(&str, TypeHandle)> = names
        .iter()
        .map(String::as_str)
        .zip(types.clone())
        .collect();
    let signature = hw::ModuleType::from_ports(ctx, &ports, &[]).unwrap();
    let module = hw::ModuleOp::new(ctx, "fixture".try_into().unwrap(), signature);
    (module.get_body(ctx), types)
}

/// Every (operands, results, regions) shape tried for each op.
fn shapes(
    body: Ptr<BasicBlock>,
    ctx: &Context,
    types: &[TypeHandle],
) -> Vec<(Vec<Value>, Vec<TypeHandle>, usize)> {
    let args: Vec<Value> = (0..types.len())
        .map(|i| body.deref(ctx).get_argument(i))
        .collect();
    let (i1, i8, clk, rst, mem) = (args[0], args[1], args[2], args[3], args[4]);
    let (t_i1, t_i8, t_clk, t_rst, t_mem) = (types[0], types[1], types[2], types[3], types[4]);

    // Untyped grid: wrong counts and wrong types, caught by interface checks.
    let operand_sets: Vec<Vec<Value>> = (0..=5)
        .flat_map(|n| [vec![i8; n], vec![i1; n]])
        .chain([args.clone(), args.iter().rev().copied().collect()])
        .collect();
    let mut out = Vec::new();
    for opds in &operand_sets {
        for nres in 0..=2 {
            for res_ty in [t_i8, t_i1] {
                for regions in 0..=1 {
                    out.push((opds.clone(), vec![res_ty; nres], regions));
                }
            }
        }
    }

    // Well-typed signatures that real ops use. Without attributes these pass
    // the operand/result type checks and reach the attribute checks, which is
    // where verifiers tend to `.expect()`. Every op is tried with every one.
    let signatures: Vec<(Vec<Value>, Vec<TypeHandle>)> = vec![
        (vec![clk, i8], vec![t_i8]),          // seq.compreg / always_ff_no_reset
        (vec![clk, i8, rst, i8], vec![t_i8]), // seq.firreg
        (vec![clk, i8, rst, i8], vec![]),     // sv.always_ff
        (vec![clk, i1], vec![t_clk]),         // seq.clock_gate
        (vec![rst], vec![t_i1]),              // seq.from_reset
        (vec![i1], vec![t_rst]),              // seq.to_reset
        (vec![], vec![t_mem]),                // seq.hlmem / sv.mem_decl
        (vec![clk, mem, i8], vec![t_i8]),     // memory reads
        (vec![clk, mem, i8, i8, i1], vec![]), // memory writes
        (vec![i1, i8, i8], vec![t_i8]),       // mux
        (vec![i8, i8], vec![t_i1]),           // comparisons
    ];
    for (opds, res) in signatures {
        out.push((opds, res, 0));
    }
    out
}

#[test]
fn verifiers_never_panic() {
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {})); // keep the output readable
    let mut panicking = BTreeSet::new();
    let mut first_panic = Vec::new();

    for (name, build) in all_ops() {
        let mut ctx = Context::new();
        register_all(&mut ctx);
        let (body, types) = fixture(&mut ctx);
        for (opds, res, regions) in shapes(body, &ctx, &types) {
            let (nopds, nres) = (opds.len(), res.len());
            let op = build(&mut ctx, opds, res, regions);
            op.insert_at_back(body, &ctx);
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                let _ = verify_op(&*Operation::get_op_dyn(op, &ctx), &ctx);
            }));
            if let Err(payload) = outcome
                && panicking.insert(name)
            {
                let msg = payload
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                first_panic.push(format!(
                    "  {name} ({nopds} operands, {nres} results, {regions} regions): {}",
                    msg.lines().next().unwrap_or("")
                ));
            }
        }
    }
    std::panic::set_hook(previous_hook);

    let known: BTreeSet<&str> = KNOWN_PANICKING_OPS.iter().copied().collect();
    let new: Vec<_> = panicking.difference(&known).collect();
    let fixed: Vec<_> = known.difference(&panicking).collect();
    assert!(
        new.is_empty() && fixed.is_empty(),
        "verifier totality ratchet out of date.\n\
         Newly panicking (fix the verifier to return an error):\n{}\n\
         No longer panicking (remove from KNOWN_PANICKING_OPS): {fixed:?}\n\
         Current full list: {panicking:?}",
        first_panic
            .iter()
            .filter(|line| new.iter().any(|n| line.starts_with(&format!("  {n} "))))
            .cloned()
            .collect::<Vec<_>>()
            .join("\n"),
    );
}
