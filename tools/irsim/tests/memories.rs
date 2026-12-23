//! `synth::lower_memories` against the simulator's memory model: the lowered
//! memory must give every bit that the memory specifies.

use irsim::{Sim, Word};
use pliron::{
    builtin::{
        op_interfaces::SymbolOpInterface,
        types::{IntegerType, Signedness},
    },
    common_traits::Named,
    context::Context,
    linked_list::ContainsLinkedList,
    op::{Op, verify_op},
    operation::Operation,
    r#type::TypeHandle,
    value::Value,
};
use pliron_circt::{
    hw::{ModuleOp, ModuleType, OutputOp, validation::validate_design},
    register_all,
    seq::{ClockGateOp, ClockType, CompRegOp, HLMemOp, HLMemReadOp, HLMemWriteOp, MemoryType},
    synth::{
        Flatten, Form, LowerOptions, MAX_REGISTER_WORDS, canonicalize_and_inv, check_form,
        lower_comb, lower_memories, lower_memory_to_macro,
    },
};

#[derive(Clone, Copy, Debug)]
struct Shape {
    depth: u64,
    width: u32,
    address: u32,
    reads: usize,
    writes: usize,
    read_policy: &'static str,
    write_policy: &'static str,
}

fn context() -> Context {
    let mut ctx = Context::new();
    register_all(&mut ctx);
    ctx
}

fn int(ctx: &Context, w: u32) -> TypeHandle {
    IntegerType::get(ctx, w, Signedness::Signless).into()
}

fn names(prefix: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("{prefix}{i}")).collect()
}

/// A module that is only a memory. Its ports are `clk`, then `ra<i>`, then
/// `wa<i>`, `wd<i>` and `we<i>`, and the outputs `rd<i>`. With `other_clock`
/// the last port of that kind uses the clock `clk2`.
fn build(ctx: &mut Context, s: Shape, other_clock: Option<&str>) -> ModuleOp {
    let (i1, data, address) = (int(ctx, 1), int(ctx, s.width), int(ctx, s.address));
    let clock: TypeHandle = ClockType::get(ctx).into();
    let mut inputs = vec![("clk".to_string(), clock)];
    inputs.extend(names("ra", s.reads).into_iter().map(|n| (n, address)));
    for (prefix, ty) in [("wa", address), ("wd", data), ("we", i1)] {
        inputs.extend(names(prefix, s.writes).into_iter().map(|n| (n, ty)));
    }
    let clk2 = inputs.len();
    if other_clock.is_some() {
        inputs.push(("clk2".to_string(), clock));
    }
    let outputs: Vec<_> = names("rd", s.reads)
        .into_iter()
        .map(|n| (n, data))
        .collect();
    let i: Vec<(&str, TypeHandle)> = inputs.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    let o: Vec<(&str, TypeHandle)> = outputs.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    let sig = ModuleType::from_ports(ctx, &i, &o).unwrap();
    let m = ModuleOp::new(ctx, "m".try_into().unwrap(), sig);
    let body = m.get_body(ctx);
    let input = |ctx: &Context, i: usize| m.get_input(ctx, i);

    let ty: TypeHandle = MemoryType::get(ctx, s.depth, data).into();
    let mem = HLMemOp::new(ctx, ty, s.read_policy);
    mem.set_write_conflict(ctx, s.write_policy);
    let handle = mem.result(ctx);
    let clock_of = |ctx: &Context, kind: &str, i: usize, n: usize| {
        let other = other_clock == Some(kind) && i + 1 == n;
        input(ctx, if other { clk2 } else { 0 })
    };
    let mut results: Vec<Value> = Vec::new();
    for r in 0..s.reads {
        let (clk, addr) = (clock_of(ctx, "read", r, s.reads), input(ctx, 1 + r));
        let read = HLMemReadOp::new(ctx, clk, handle, addr, data);
        // Ports may come before the memory: the body is a graph.
        read.get_operation().insert_at_back(body, ctx);
        results.push(read.result(ctx));
    }
    mem.get_operation().insert_at_back(body, ctx);
    for w in 0..s.writes {
        let first = 1 + s.reads;
        let clk = clock_of(ctx, "write", w, s.writes);
        let [a, d, e] = [0, 1, 2].map(|k| input(ctx, first + k * s.writes + w));
        let write = HLMemWriteOp::new(ctx, clk, handle, a, d, e);
        write.get_operation().insert_at_back(body, ctx);
    }
    let out = OutputOp::new(ctx, results);
    out.get_operation().insert_at_back(body, ctx);
    verify_op(&m, ctx).expect("the memory verifies");
    m
}

/// A small generator (xorshift): the test needs variety, not quality.
struct Rng(u64);

impl Rng {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % bound
    }
}

/// Every bit `want` specifies is specified and equal in `got`.
fn refines(got: &Word, want: &Word) -> bool {
    let [got_x, got, want_x, want] =
        [&got.unknown(), got.bits(), &want.unknown(), want.bits()].map(|v| v.to_u64());
    (got_x | (got ^ want)) & !want_x == 0
}

/// Drive the memory and its lowerings with the same inputs. Returns how many
/// read words were specified.
fn check(s: Shape, cycles: usize) -> usize {
    let mut ctx = context();
    let reference = build(&mut ctx, s, None);
    let mut reference = Sim::new(&ctx, &[reference], "m").unwrap();
    let mut lowered = Vec::new();
    for to_synth in [false, true] {
        let mut ctx = context();
        let m = build(&mut ctx, s, None);
        let body = m.get_body(&ctx);
        assert_eq!(lower_memories(&mut ctx, body).unwrap(), 1);
        assert_eq!(lower_memories(&mut ctx, body).unwrap(), 0);
        verify_op(&m, &ctx).unwrap_or_else(|e| panic!("{s:?}: {e}"));
        if to_synth {
            lower_comb(&mut ctx, body, LowerOptions::default()).unwrap();
            canonicalize_and_inv(&mut ctx, body, Flatten::Yes).unwrap();
            check_form(&ctx, &m, Form::Synth).unwrap_or_else(|e| panic!("{s:?}: {e}"));
        }
        lowered.push(Sim::new(&ctx, &[m], "m").unwrap());
    }

    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut specified = 0;
    for cycle in 0..cycles {
        let mut inputs = Vec::new();
        // Few distinct addresses, so that ports often meet. All addresses,
        // also out of bounds, come up.
        let near = rng.next(1 << s.address);
        for (prefix, n) in [("ra", s.reads), ("wa", s.writes)] {
            for name in names(prefix, n) {
                let far = rng.next(3) == 0;
                inputs.push((name, if far { rng.next(1 << s.address) } else { near }));
            }
        }
        inputs.extend(
            names("wd", s.writes)
                .into_iter()
                .map(|n| (n, rng.next(1 << s.width))),
        );
        inputs.extend(names("we", s.writes).into_iter().map(|n| (n, rng.next(2))));
        for sim in lowered.iter_mut().chain([&mut reference]) {
            for (name, v) in &inputs {
                sim.set_u64(name, *v).unwrap();
            }
            sim.tick().unwrap();
        }
        for rd in names("rd", s.reads) {
            let want = reference.get(&rd).unwrap();
            specified += usize::from(want.is_known());
            for (sim, form) in lowered.iter_mut().zip(["comb", "synth"]) {
                let got = sim.get(&rd).unwrap();
                assert!(
                    refines(&got, &want),
                    "{s:?} as {form}, cycle {cycle}, {rd}: got {got:?}, want {want:?}\n{inputs:?}"
                );
            }
        }
    }
    specified
}

const READ_POLICIES: [&str; 3] = ["read-first", "write-first", "undefined"];
const WRITE_POLICIES: [&str; 2] = ["last-wins", "undefined"];

fn check_policy(read_policy: &'static str) {
    // Depths that are and are not powers of two, and addresses wider than
    // the depth needs.
    for (depth, address) in [(1, 1), (2, 1), (3, 2), (4, 2), (5, 3), (8, 4), (13, 4)] {
        for write_policy in WRITE_POLICIES {
            for (reads, writes) in [(1, 1), (2, 1), (1, 3), (2, 2)] {
                let s = Shape {
                    depth,
                    width: 4,
                    address,
                    reads,
                    writes,
                    read_policy,
                    write_policy,
                };
                let specified = check(s, 400);
                assert!(specified > 30, "{s:?}: only {specified} words compared");
            }
        }
    }
}

#[test]
fn registers_implement_read_first() {
    check_policy("read-first");
}

#[test]
fn registers_implement_write_first() {
    check_policy("write-first");
}

#[test]
fn registers_implement_undefined_reads() {
    check_policy("undefined");
}

const SMALL: Shape = Shape {
    depth: 4,
    width: 8,
    address: 2,
    reads: 1,
    writes: 1,
    read_policy: "read-first",
    write_policy: "last-wins",
};

#[test]
fn memories_that_registers_cannot_implement_are_errors() {
    let lower = |s: Shape, other_clock: Option<&str>| {
        let mut ctx = context();
        let m = build(&mut ctx, s, other_clock);
        let body = m.get_body(&ctx);
        let before = body.deref(&ctx).iter(&ctx).count();
        let result = lower_memories(&mut ctx, body).map_err(|e| e.to_string());
        if result.is_err() {
            // Nothing was changed.
            assert_eq!(body.deref(&ctx).iter(&ctx).count(), before);
        }
        verify_op(&m, &ctx).unwrap();
        result
    };
    let two = Shape {
        writes: 2,
        reads: 2,
        ..SMALL
    };
    assert!(
        lower(two, Some("write"))
            .unwrap_err()
            .contains("two clocks")
    );
    // Reading on another clock is fine, unless writes are to be forwarded.
    for read_policy in READ_POLICIES {
        let result = lower(Shape { read_policy, ..two }, Some("read"));
        if read_policy == "write-first" {
            assert!(result.unwrap_err().contains("another clock"));
        } else {
            assert_eq!(result, Ok(1));
        }
    }
    let deep = Shape {
        depth: MAX_REGISTER_WORDS + 1,
        address: 17,
        ..SMALL
    };
    assert!(lower(deep, None).unwrap_err().contains("too deep"));
}

#[test]
fn memories_without_reads_or_writes() {
    for (reads, writes) in [(0, 1), (2, 0), (0, 0)] {
        let mut ctx = context();
        let m = build(
            &mut ctx,
            Shape {
                reads,
                writes,
                ..SMALL
            },
            None,
        );
        let body = m.get_body(&ctx);
        assert_eq!(lower_memories(&mut ctx, body).unwrap(), 1);
        verify_op(&m, &ctx).unwrap();
        if reads == 0 {
            // Only `hw.output` is left.
            assert_eq!(body.deref(&ctx).iter(&ctx).count(), 1);
        }
    }
}

/// A write port on a gated clock keeps it.
#[test]
fn a_gated_write_clock_is_kept() {
    let mut ctx = context();
    let (i1, i8) = (int(&ctx, 1), int(&ctx, 8));
    let clock: TypeHandle = ClockType::get(&ctx).into();
    let ports = [("clk", clock), ("en", i1), ("a", i1), ("d", i8), ("we", i1)];
    let sig = ModuleType::from_ports(&ctx, &ports, &[("q", i8)]).unwrap();
    let m = ModuleOp::new(&mut ctx, "m".try_into().unwrap(), sig);
    let body = m.get_body(&ctx);
    let [clk, en, a, d, we] = [0, 1, 2, 3, 4].map(|i| m.get_input(&ctx, i));
    let gate = ClockGateOp::new(&mut ctx, clk, en, clock);
    let gated = gate.result(&ctx);
    let ty: TypeHandle = MemoryType::get(&ctx, 2, i8).into();
    let mem = HLMemOp::new(&mut ctx, ty, "read-first");
    let handle = mem.result(&ctx);
    let write = HLMemWriteOp::new(&mut ctx, gated, handle, a, d, we);
    let read = HLMemReadOp::new(&mut ctx, clk, handle, a, i8);
    let q = read.result(&ctx);
    let out = OutputOp::new(&mut ctx, vec![q]);
    for op in [
        gate.get_operation(),
        mem.get_operation(),
        write.get_operation(),
        read.get_operation(),
        out.get_operation(),
    ] {
        op.insert_at_back(body, &ctx);
    }
    let name = |name: &str| name.try_into().unwrap();
    mem.result(&ctx).set_name(&ctx, Some(name("m")));
    lower_memories(&mut ctx, body).unwrap();
    let names: Vec<String> = body
        .deref(&ctx)
        .iter(&ctx)
        .filter(|op| Operation::is_op::<CompRegOp>(*op, &ctx))
        .filter_map(|op| op.deref(&ctx).get_result(0).given_name(&ctx))
        .map(|n| n.to_string())
        .collect();
    assert_eq!(names[..2], ["m_0", "m_1"]);
    let mut sim = Sim::new(&ctx, &[m], "m").unwrap();
    let mut step = |en: u64, d: u64| {
        for (port, v) in [("en", en), ("a", 1), ("d", d), ("we", 1)] {
            sim.set_u64(port, v).unwrap();
        }
        sim.tick().unwrap();
        sim.get("q").unwrap().bits().to_u64()
    };
    step(1, 7);
    assert_eq!(step(0, 9), 7);
    assert_eq!(step(0, 9), 7); // the gated write did not happen
    assert_eq!(step(1, 9), 7);
    assert_eq!(step(0, 0), 9);
}

/// The memory of a module made by `build`.
fn memory(ctx: &Context, m: &ModuleOp) -> HLMemOp {
    let body = m.get_body(ctx);
    let mut ops = body.deref(ctx).iter(ctx);
    ops.find_map(|op| Operation::get_op::<HLMemOp>(op, ctx))
        .unwrap()
}

#[test]
fn a_macro_instance_matches_its_declaration() {
    let mut ctx = context();
    let s = Shape {
        reads: 2,
        writes: 1,
        ..SMALL
    };
    let m = build(&mut ctx, s, None);
    let (body, mem) = (m.get_body(&ctx), memory(&ctx, &m));
    let ram = lower_memory_to_macro(&mut ctx, body, &mem, "u_ram").unwrap();
    assert_eq!(
        ram.get_symbol_name(&ctx).to_string(),
        "seq_mem_4x8_a2_2r1w_read_first_last_wins"
    );
    validate_design(&ctx, &[m], &[ram]).unwrap();
    check_form(&ctx, &m, Form::Synth).unwrap();
    // Without the declaration the reference does not resolve.
    assert!(validate_design(&ctx, &[m], &[]).is_err());

    // Other behaviour, other name.
    let s = Shape {
        read_policy: "write-first",
        ..s
    };
    let other = build(&mut ctx, s, None);
    let (body, mem) = (other.get_body(&ctx), memory(&ctx, &other));
    let other = lower_memory_to_macro(&mut ctx, body, &mem, "u_ram").unwrap();
    assert_ne!(other.get_symbol_name(&ctx), ram.get_symbol_name(&ctx));

    let s = Shape {
        reads: 0,
        writes: 0,
        ..SMALL
    };
    let none = build(&mut ctx, s, None);
    let (body, mem) = (none.get_body(&ctx), memory(&ctx, &none));
    let e = lower_memory_to_macro(&mut ctx, body, &mem, "u_ram")
        .err()
        .unwrap();
    assert!(e.to_string().contains("without ports"));
    verify_op(&none, &ctx).unwrap();
}
