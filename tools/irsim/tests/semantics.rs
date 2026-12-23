//! The `seq` contracts of `docs/seq_dialect.md`, on hand-built IR. The
//! reference designs (`g1.rs`) do not reach most of these cases.

use irsim::{Sim, SimError};
use pliron::{
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::Context,
    identifier::Identifier,
    op::Op,
    r#type::TypeHandle,
    utils::apint::APInt,
    value::Value,
};
use pliron_circt::{
    comb::{AddOp, NotOp},
    hw::{ConstantOp, InstanceOp, ModuleOp, ModuleType, OutputOp, WireOp},
    register_all,
    seq::{
        ClockGateOp, ClockType, CompRegOp, FirRegOp, FromResetOp, HLMemOp, HLMemReadOp,
        HLMemWriteOp, MemoryType, ResetType, ToResetOp,
    },
};
use std::num::NonZero;

fn context() -> Context {
    let mut ctx = Context::new();
    register_all(&mut ctx);
    ctx
}

fn int(ctx: &Context, w: u32) -> TypeHandle {
    IntegerType::get(ctx, w, Signedness::Signless).into()
}

fn clock(ctx: &Context) -> TypeHandle {
    ClockType::get(ctx).into()
}

fn reset(ctx: &Context) -> TypeHandle {
    ResetType::get(ctx).into()
}

/// Build a module: `body` gets the input values and returns the outputs.
fn module(
    ctx: &mut Context,
    name: &str,
    inputs: &[(&str, TypeHandle)],
    outputs: &[(&str, TypeHandle)],
    body: impl FnOnce(&mut Context, &dyn Fn(&Context, &dyn Op), &[Value]) -> Vec<Value>,
) -> ModuleOp {
    let sig = ModuleType::from_ports(ctx, inputs, outputs).unwrap();
    let m = ModuleOp::new(ctx, name.try_into().unwrap(), sig);
    let block = m.get_body(ctx);
    let args: Vec<Value> = (0..inputs.len()).map(|i| m.get_input(ctx, i)).collect();
    let add = move |ctx: &Context, op: &dyn Op| op.get_operation().insert_at_back(block, ctx);
    let outs = body(ctx, &add, &args);
    let out = OutputOp::new(ctx, outs);
    add(ctx, &out);
    m
}

fn constant(ctx: &mut Context, w: u32, v: u64) -> ConstantOp {
    let ty = IntegerType::get(ctx, w, Signedness::Signless);
    let bits = APInt::from_u64(v, NonZero::new(w as usize).unwrap());
    ConstantOp::new(ctx, IntegerAttr::new(ty, bits))
}

/// The value of `port`, or `None` if any of its bits is a don't-care.
fn out(sim: &mut Sim, port: &str) -> Option<u64> {
    let v = sim.get(port).unwrap();
    v.is_known().then(|| v.bits().to_u64())
}

/// `q` is a register of `d` with a reset to 5.
fn reset_register(is_async: bool, polarity: &'static str) -> Sim {
    let mut ctx = context();
    let (c, r, i8) = (clock(&ctx), reset(&ctx), int(&ctx, 8));
    let m = module(
        &mut ctx,
        "m",
        &[("clk", c), ("rst", r), ("d", i8)],
        &[("q", i8)],
        |ctx, add, a| {
            let five = constant(ctx, 8, 5);
            add(ctx, &five);
            let rv = five.result(ctx);
            let polarity = polarity.to_string();
            let q = FirRegOp::new(ctx, a[0], a[2], a[1], rv, i8, is_async, polarity);
            add(ctx, &q);
            vec![q.result(ctx)]
        },
    );
    Sim::new(&ctx, &[m], "m").unwrap()
}

#[test]
fn a_register_is_undefined_until_its_first_edge() {
    let mut s = reset_register(false, "active_high");
    s.set_u64("rst", 0).unwrap();
    s.set_u64("d", 9).unwrap();
    assert_eq!(out(&mut s, "q"), None);
    s.tick().unwrap();
    assert_eq!(out(&mut s, "q"), Some(9));
}

#[test]
fn a_sync_reset_acts_only_at_the_edge_and_has_priority() {
    let mut s = reset_register(false, "active_high");
    s.set_u64("rst", 0).unwrap();
    s.set_u64("d", 9).unwrap();
    s.tick().unwrap();
    s.set_u64("rst", 1).unwrap();
    assert_eq!(out(&mut s, "q"), Some(9));
    s.tick().unwrap();
    assert_eq!(out(&mut s, "q"), Some(5));
}

#[test]
fn an_async_reset_acts_at_once_and_its_value_stays_after_release() {
    let mut s = reset_register(true, "active_low");
    s.set_u64("d", 9).unwrap();
    s.set_u64("rst", 1).unwrap();
    s.tick().unwrap();
    assert_eq!(out(&mut s, "q"), Some(9));
    s.set_u64("rst", 0).unwrap();
    assert_eq!(out(&mut s, "q"), Some(5));
    s.set_u64("rst", 1).unwrap();
    assert_eq!(out(&mut s, "q"), Some(5));
    // Held through an edge while asserted.
    s.set_u64("rst", 0).unwrap();
    s.tick().unwrap();
    assert_eq!(out(&mut s, "q"), Some(5));
    s.set_u64("rst", 1).unwrap();
    s.tick().unwrap();
    assert_eq!(out(&mut s, "q"), Some(9));
}

#[test]
fn an_unknown_reset_leaves_only_the_agreeing_bits() {
    let mut s = reset_register(false, "active_high");
    s.set_u64("d", 5).unwrap();
    s.tick().unwrap(); // `rst` was never set
    assert_eq!(out(&mut s, "q"), Some(5));
    s.set_u64("d", 4).unwrap();
    s.tick().unwrap();
    assert_eq!(s.get("q").unwrap().unknown().to_u64(), 1);
}

#[test]
fn a_gated_clock_ticks_only_when_enabled() {
    let mut ctx = context();
    let (c, i1, i8) = (clock(&ctx), int(&ctx, 1), int(&ctx, 8));
    let m = module(
        &mut ctx,
        "m",
        &[("clk", c), ("en", i1), ("d", i8)],
        &[("q", i8)],
        |ctx, add, a| {
            let g = ClockGateOp::new(ctx, a[0], a[1], c);
            add(ctx, &g);
            let gated = g.result(ctx);
            let q = CompRegOp::new(ctx, gated, a[2], i8);
            add(ctx, &q);
            vec![q.result(ctx)]
        },
    );
    let mut s = Sim::new(&ctx, &[m], "m").unwrap();
    s.set_u64("en", 1).unwrap();
    s.set_u64("d", 1).unwrap();
    s.tick().unwrap();
    s.set_u64("en", 0).unwrap();
    s.set_u64("d", 2).unwrap();
    s.tick().unwrap();
    assert_eq!(out(&mut s, "q"), Some(1));
    s.set_u64("en", 1).unwrap();
    s.tick().unwrap();
    assert_eq!(out(&mut s, "q"), Some(2));
}

#[test]
fn registers_on_different_clocks_tick_apart_and_sample_before_the_edge() {
    let mut ctx = context();
    let (c, i8) = (clock(&ctx), int(&ctx, 8));
    let m = module(
        &mut ctx,
        "m",
        &[("ca", c), ("cb", c), ("d", i8)],
        &[("a", i8), ("a2", i8), ("b", i8)],
        |ctx, add, v| {
            let a = CompRegOp::new(ctx, v[0], v[2], i8);
            add(ctx, &a);
            let first = a.result(ctx);
            let a2 = CompRegOp::new(ctx, v[0], first, i8);
            add(ctx, &a2);
            let b = CompRegOp::new(ctx, v[1], v[2], i8);
            add(ctx, &b);
            vec![first, a2.result(ctx), b.result(ctx)]
        },
    );
    let mut s = Sim::new(&ctx, &[m], "m").unwrap();
    assert!(matches!(s.tick(), Err(SimError::ClockCount(2))));
    s.set_u64("d", 1).unwrap();
    s.tick_clock("ca").unwrap();
    s.set_u64("d", 2).unwrap();
    s.tick_clock("ca").unwrap();
    assert_eq!(out(&mut s, "a"), Some(2));
    assert_eq!(out(&mut s, "a2"), Some(1));
    assert_eq!(out(&mut s, "b"), None);
    s.tick_clock("cb").unwrap();
    assert_eq!(out(&mut s, "b"), Some(2));
    assert_eq!(out(&mut s, "a2"), Some(1));
}

/// A memory of 5 bytes with one read port and two write ports. The address
/// has 3 bits, so 5, 6 and 7 are out of bounds.
fn memory(policy: &'static str) -> Sim {
    memory_with(policy, "undefined")
}

fn memory_with(policy: &'static str, conflict: &'static str) -> Sim {
    let mut ctx = context();
    let (c, i1, i3, i8) = (clock(&ctx), int(&ctx, 1), int(&ctx, 3), int(&ctx, 8));
    let m = module(
        &mut ctx,
        "m",
        &[
            ("clk", c),
            ("ra", i3),
            ("wa", i3),
            ("wd", i8),
            ("we", i1),
            ("wa2", i3),
            ("wd2", i8),
            ("we2", i1),
        ],
        &[("rd", i8)],
        |ctx, add, a| {
            let ty: TypeHandle = MemoryType::get(ctx, 5, i8).into();
            let mem = HLMemOp::new(ctx, ty, policy.to_string());
            mem.set_write_conflict(ctx, conflict.to_string());
            add(ctx, &mem);
            let mem = mem.result(ctx);
            let w = HLMemWriteOp::new(ctx, a[0], mem, a[2], a[3], a[4]);
            add(ctx, &w);
            let w = HLMemWriteOp::new(ctx, a[0], mem, a[5], a[6], a[7]);
            add(ctx, &w);
            let r = HLMemReadOp::new(ctx, a[0], mem, a[1], i8);
            add(ctx, &r);
            vec![r.result(ctx)]
        },
    );
    let mut s = Sim::new(&ctx, &[m], "m").unwrap();
    for p in ["we", "we2", "wa", "wa2", "ra", "wd", "wd2"] {
        s.set_u64(p, 0).unwrap();
    }
    s
}

fn write(s: &mut Sim, addr: u64, data: u64) {
    s.set_u64("wa", addr).unwrap();
    s.set_u64("wd", data).unwrap();
    s.set_u64("we", 1).unwrap();
    s.tick().unwrap();
    s.set_u64("we", 0).unwrap();
}

fn read(s: &mut Sim, addr: u64) -> Option<u64> {
    s.set_u64("ra", addr).unwrap();
    s.tick().unwrap();
    out(s, "rd")
}

#[test]
fn read_during_write_follows_the_policy() {
    for (policy, want) in [
        ("read-first", Some(1)),
        ("write-first", Some(2)),
        ("undefined", None),
    ] {
        let mut s = memory(policy);
        write(&mut s, 3, 1);
        s.set_u64("ra", 3).unwrap();
        write(&mut s, 3, 2);
        assert_eq!(out(&mut s, "rd"), want, "{policy}");
        assert_eq!(read(&mut s, 3), Some(2), "{policy}");
        // A write to another word does not disturb the read.
        s.set_u64("ra", 3).unwrap();
        write(&mut s, 1, 7);
        assert_eq!(out(&mut s, "rd"), Some(2), "{policy}");
    }
}

#[test]
fn unwritten_words_and_out_of_bounds_accesses() {
    let mut s = memory("read-first");
    assert_eq!(read(&mut s, 0), None);
    for a in 0..5 {
        write(&mut s, a, 10 + a);
    }
    write(&mut s, 6, 99); // no effect, on any word
    for a in 0..5 {
        assert_eq!(read(&mut s, a), Some(10 + a));
    }
    assert_eq!(read(&mut s, 6), None);
}

#[test]
fn conflicting_writes_leave_the_differing_bits_undefined() {
    let mut s = memory("read-first");
    s.set_u64("wa2", 2).unwrap();
    s.set_u64("wd2", 0b0110).unwrap();
    s.set_u64("we2", 1).unwrap();
    write(&mut s, 2, 0b0101);
    s.set_u64("we2", 0).unwrap();
    assert_eq!(read(&mut s, 2), None);
    assert_eq!(s.get("rd").unwrap().unknown().to_u64(), 0b0011);
}

#[test]
fn the_last_write_wins_if_the_policy_says_so() {
    // The port on `wa2` is the later op.
    for policy in ["read-first", "write-first"] {
        let mut s = memory_with(policy, "last-wins");
        write(&mut s, 2, 1);
        s.set_u64("ra", 2).unwrap();
        s.set_u64("wa2", 2).unwrap();
        s.set_u64("wd2", 0b0110).unwrap();
        s.set_u64("we2", 1).unwrap();
        write(&mut s, 2, 0b0101);
        let now = if policy == "read-first" { 1 } else { 0b0110 };
        assert_eq!(out(&mut s, "rd"), Some(now), "{policy}");
        // Without a conflict, both writes are stored.
        write(&mut s, 3, 9);
        s.set_u64("we2", 0).unwrap();
        assert_eq!(read(&mut s, 2), Some(0b0110));
        assert_eq!(read(&mut s, 3), Some(9));
        // The first write is stored when the second is disabled.
        write(&mut s, 2, 0b0101);
        assert_eq!(read(&mut s, 2), Some(0b0101));
        // If the second may be enabled, the word is one of the two.
        s.set("we2", irsim::Word::undefined(1)).unwrap();
        write(&mut s, 2, 0b0101);
        s.set_u64("we2", 0).unwrap();
        read(&mut s, 2);
        assert_eq!(s.get("rd").unwrap().unknown().to_u64(), 0b0011);
    }
}

#[test]
fn a_write_with_an_unknown_address_may_hit_any_word() {
    let mut s = memory("read-first");
    write(&mut s, 0, 1);
    write(&mut s, 1, 3);
    s.set("wa", irsim::Word::undefined(3)).unwrap();
    s.set_u64("wd", 1).unwrap();
    s.set_u64("we", 1).unwrap();
    s.tick().unwrap();
    s.set_u64("we", 0).unwrap();
    assert_eq!(read(&mut s, 0), Some(1)); // it held the same data
    assert_eq!(read(&mut s, 1), None);
}

/// `inc(a) = a + 1`, instantiated twice in a chain, with the parent using
/// each result before the instance that makes it.
#[test]
fn instances_are_elaborated_separately() {
    let mut ctx = context();
    let (c, i8) = (clock(&ctx), int(&ctx, 8));
    let ports = [("clk", c), ("a", i8)];
    let inc = module(&mut ctx, "inc", &ports, &[("y", i8)], |ctx, add, a| {
        let one = constant(ctx, 8, 1);
        add(ctx, &one);
        let one = one.result(ctx);
        let sum = AddOp::new(ctx, vec![a[1], one], i8);
        add(ctx, &sum);
        let sum = sum.result(ctx);
        let q = CompRegOp::new(ctx, a[0], sum, i8);
        add(ctx, &q);
        let q = q.result(ctx);
        let w = WireOp::new(ctx, "q".to_string().into(), q);
        add(ctx, &w);
        vec![w.result(ctx)]
    });
    let top = module(&mut ctx, "top", &ports, &[("y", i8)], |ctx, add, a| {
        let name: Identifier = "inc".try_into().unwrap();
        let u0 = InstanceOp::new(
            ctx,
            "u0".to_string().into(),
            name.clone().into(),
            a.to_vec(),
            vec![i8],
        );
        let mid = u0.results(ctx)[0];
        let u1 = InstanceOp::new(
            ctx,
            "u1".to_string().into(),
            name.into(),
            vec![a[0], mid],
            vec![i8],
        );
        add(ctx, &u1);
        add(ctx, &u0);
        vec![u1.results(ctx)[0]]
    });
    let mut s = Sim::new(&ctx, &[inc, top], "top").unwrap();
    s.set_u64("a", 3).unwrap();
    s.tick().unwrap();
    s.tick().unwrap();
    assert_eq!(out(&mut s, "y"), Some(5));
    assert_eq!(s.wire("u0.q").unwrap().bits().to_u64(), 4);
    assert_eq!(s.wire("u1.q").unwrap().bits().to_u64(), 5);
    assert!(matches!(
        Sim::new(&ctx, &[inc, top], "nope"),
        Err(SimError::NoModule(_))
    ));
}

#[test]
fn a_combinational_cycle_is_an_error_not_a_hang() {
    let mut ctx = context();
    let i1 = int(&ctx, 1);
    // `y = ~a` in a child, connected back to itself in the parent.
    let inv = module(
        &mut ctx,
        "inv",
        &[("a", i1)],
        &[("y", i1)],
        |ctx, add, a| {
            let n = NotOp::new(ctx, a[0], i1);
            add(ctx, &n);
            vec![n.result(ctx)]
        },
    );
    let top = module(
        &mut ctx,
        "top",
        &[("a", i1)],
        &[("y", i1)],
        |ctx, add, a| {
            let name: Identifier = "inv".try_into().unwrap();
            let u = InstanceOp::new(
                ctx,
                "u".to_string().into(),
                name.into(),
                vec![a[0]],
                vec![i1],
            );
            add(ctx, &u);
            let y = u.results(ctx)[0];
            pliron::operation::Operation::replace_operand(u.get_operation(), ctx, 0, y);
            vec![y]
        },
    );
    // The module verifier or the simulator's own check, whichever is first.
    assert!(matches!(
        Sim::new(&ctx, &[inv, top], "top"),
        Err(SimError::Invalid(_) | SimError::CombCycle(_))
    ));
}

#[test]
fn bad_port_names_and_widths_are_errors() {
    let mut s = reset_register(false, "active_high");
    assert!(matches!(
        s.set_u64("nope", 0),
        Err(SimError::NoSuchName(..))
    ));
    assert!(matches!(s.set_u64("clk", 0), Err(SimError::NoSuchName(..))));
    assert!(matches!(
        s.set("d", irsim::Word::undefined(4)),
        Err(SimError::Width {
            want: 8,
            got: 4,
            ..
        })
    ));
}

#[test]
fn a_reset_through_logic_acts_at_once() {
    // The register resets while its reset is low, and that is the inverse of
    // the port, so it resets while the port is high.
    let mut ctx = context();
    let (c, r, i8) = (clock(&ctx), reset(&ctx), int(&ctx, 8));
    let m = module(
        &mut ctx,
        "m",
        &[("clk", c), ("rst", r), ("d", i8)],
        &[("q", i8)],
        |ctx, add, a| {
            let five = constant(ctx, 8, 5);
            add(ctx, &five);
            let level = FromResetOp::new(ctx, a[1]);
            add(ctx, &level);
            let level = level.result(ctx);
            let not = NotOp::new(ctx, level, int(ctx, 1));
            add(ctx, &not);
            let not = not.result(ctx);
            let inverted = ToResetOp::new(ctx, not);
            add(ctx, &inverted);
            let (inverted, five) = (inverted.result(ctx), five.result(ctx));
            let low = "active_low".to_string();
            let q = FirRegOp::new(ctx, a[0], a[2], inverted, five, i8, true, low);
            add(ctx, &q);
            vec![q.result(ctx)]
        },
    );
    let mut s = Sim::new(&ctx, &[m], "m").unwrap();
    s.set_u64("rst", 0).unwrap();
    s.set_u64("d", 9).unwrap();
    s.tick().unwrap();
    assert_eq!(out(&mut s, "q"), Some(9));
    s.set_u64("rst", 1).unwrap();
    assert_eq!(out(&mut s, "q"), Some(5));
}

#[test]
fn a_trace_must_cover_every_port() {
    use irsim::trace::{ReplayError, replay};
    let run = |t: &str| replay(&mut reset_register(false, "active_high"), t, &[]);
    let ok = run("0 rst=1 d=ff q=5\n1 rst=0 d=ff q=ff").unwrap();
    assert_eq!((ok.cycles, ok.compared, ok.partial), (2, 2, 0));
    assert!(matches!(
        run("0 rst=1 d=ff q=6"),
        Err(ReplayError::Mismatch(_))
    ));
    for bad in [
        "0 rst=1 d=ff",         // output missing
        "0 rst=1 q=5",          // input missing
        "0 rst=1 d=1ff q=5",    // too wide
        "0 rst=1 d=xx q=5",     // not 2-state
        "0 rst=1 d=ff q=5 z=1", // unknown port
    ] {
        assert!(matches!(run(bad), Err(ReplayError::Trace { .. })), "{bad}");
    }
}
