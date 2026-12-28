//! Tests of mapping registers to flops.

use pliron::{
    basic_block::BasicBlock,
    common_traits::Named,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    printable::Printable,
    r#type::Typed,
    value::Value,
};

use super::*;
use crate::{
    comb::{ConcatOp, ExtractOp},
    hw::{ModuleOp, OutputOp},
    seq::{ClockGateOp, ClockType, CompRegOp, FirRegOp, FromResetOp, ResetType, ToResetOp},
    synth::{AndInvOp, Literal, builder::index_attr},
    test_support::{arg, constant, context, int_ty, module},
};

/// A flop with an area, a next state, the pins besides C and D, and Q.
fn flop(name: &str, area: u32, next: &str, group: &str, pins: &str) -> String {
    format!(
        "cell ({name}) {{ area : {area}; ff (IQ, IQN) {{ clocked_on : \"C\"; \
         next_state : \"{next}\"; {group} }} {pins} \
         pin (D) {{ direction : input; }} pin (C) {{ direction : input; clock : true; }} \
         pin (Q) {{ direction : output; function : \"IQ\"; }} }}\n"
    )
}

const R: &str = "pin (R) { direction : input; }";
const S: &str = "pin (S) { direction : input; }";
const E: &str = "pin (E) { direction : input; }";

fn plain() -> String {
    flop("dff_big", 9, "D", "", "")
        + &flop("dff", 5, "D", "", "")
        + &flop("dffe", 1, "(D & E) | (IQ & !E)", "", E)
        + &flop("dff_inv", 1, "!D", "", "")
}

const INVERTERS: &str = r#"
  cell (inv_big) { area : 3; pin (A) { direction : input; }
    pin (Y) { direction : output; function : "!A"; } }
  cell (inv) { area : 2; pin (A) { direction : input; }
    pin (Y) { direction : output; function : "!A"; } }
"#;

struct Design {
    ctx: Context,
    library: LibraryOp,
    module: ModuleOp,
    body: Ptr<BasicBlock>,
}

impl Design {
    /// A module with a clock, a reset and inputs of these widths.
    fn new(cells: &str, widths: &[u32]) -> Self {
        let mut ctx = context();
        let text = format!("library (l) {{ {cells} }}");
        let name = "cells".try_into().unwrap();
        let liberty = read_liberty(&mut ctx, name, &text).unwrap();
        assert!(liberty.black_boxes.is_empty());
        let mut types = vec![ClockType::get(&ctx).into(), ResetType::get(&ctx).into()];
        types.extend(widths.iter().map(|w| int_ty(&ctx, *w)));
        let (module, body) = module(&mut ctx, "top", types);
        Design {
            ctx,
            library: liberty.library,
            module,
            body,
        }
    }

    fn arg(&self, index: usize) -> Value {
        arg(&self.ctx, self.body, index)
    }

    fn append(&self, op: &impl Op) {
        op.get_operation().insert_at_back(self.body, &self.ctx);
    }

    fn register(&mut self, d: Value, name: &str) -> Value {
        let (clock, ty) = (self.arg(0), d.get_type(&self.ctx));
        let reg = CompRegOp::new(&mut self.ctx, clock, d, ty);
        self.append(&reg);
        self.name(reg.result(&self.ctx), name)
    }

    fn with_reset(&mut self, d: Value, value: Value, polarity: &str, name: &str) -> Value {
        let (clock, reset, ty) = (self.arg(0), self.arg(1), d.get_type(&self.ctx));
        let polarity = polarity.to_string();
        let reg = FirRegOp::new(&mut self.ctx, clock, d, reset, value, ty, true, polarity);
        self.append(&reg);
        self.name(reg.result(&self.ctx), name)
    }

    fn name(&mut self, v: Value, name: &str) -> Value {
        v.set_name(&self.ctx, name.try_into().ok());
        v
    }

    fn finish(&mut self, outputs: &[Value]) {
        let out = OutputOp::new(&mut self.ctx, outputs.to_vec());
        self.append(&out);
        self.module.declare_numbered_outputs(&self.ctx).unwrap();
    }

    fn map(&mut self) -> usize {
        let count = map_registers(&mut self.ctx, &self.module, &self.library).unwrap();
        let libraries = [self.library];
        check_netlist(&self.ctx, &self.module, &libraries, NetlistForm::Partial).unwrap();
        assert!(self.all::<CompRegOp>().is_empty() && self.all::<FirRegOp>().is_empty());
        count
    }

    fn error(&mut self) -> String {
        let before = self.module.disp(&self.ctx).to_string();
        let result = map_registers(&mut self.ctx, &self.module, &self.library);
        assert_eq!(self.module.disp(&self.ctx).to_string(), before);
        result.unwrap_err().disp(&self.ctx).to_string()
    }

    fn all<T: Op>(&self) -> Vec<T> {
        let body = self.body.deref(&self.ctx);
        let ops = body.iter(&self.ctx);
        ops.filter_map(|op| Operation::get_op::<T>(op, &self.ctx))
            .collect()
    }

    /// The cell and the instance name of each cell, in order.
    fn cells(&self) -> Vec<(String, String)> {
        let name = |c: &CellOp| {
            let cell = c.cell(&self.ctx).unwrap().cell.into();
            (cell, c.instance(&self.ctx).unwrap())
        };
        self.all::<CellOp>().iter().map(name).collect()
    }

    fn operands(&self, op: &impl Op) -> Vec<Value> {
        op.get_operation().deref(&self.ctx).operands().collect()
    }
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = |(a, b): &(&str, &str)| (a.to_string(), b.to_string());
    expected.iter().map(own).collect()
}

#[test]
fn a_plain_register_gets_the_smallest_plain_flop() {
    // Not the smaller ones, which have an enable or invert their input.
    let mut d = Design::new(&plain(), &[1]);
    let q = d.arg(2);
    let q = d.register(q, "state");
    d.finish(&[q]);
    assert_eq!(d.map(), 1);
    assert_eq!(d.cells(), pairs(&[("dff", "state_reg")]));
    let cell = d.all::<CellOp>()[0];
    // The pins are D and C, in this order.
    assert_eq!(d.operands(&cell), [d.arg(2), d.arg(0)]);
    let q = d.operands(&d.all::<OutputOp>()[0])[0];
    assert_eq!(cell.results(&d.ctx), [q]);
    assert_eq!(q.given_name(&d.ctx).unwrap().to_string(), "state");

    let mut d = Design::new(&plain(), &[1]);
    let q = d.arg(2);
    let q = d.register(q, "state");
    d.finish(&[q]);
    d.library.mark_dont_use(&d.ctx, "dff").unwrap();
    d.map();
    assert_eq!(d.cells(), pairs(&[("dff_big", "state_reg")]));
}

fn resets(clear: &str, preset: &str) -> String {
    let clear = format!("clear : \"{clear}\";");
    let preset = format!("preset : \"{preset}\";");
    let both = format!("{clear} {preset}");
    flop("dffr", 6, "D", &clear, R)
        + &flop("dffs", 7, "D", &preset, S)
        + &flop("dffrs", 1, "D", &both, &format!("{R} {S}"))
        + INVERTERS
}

#[test]
fn each_bit_gets_the_flop_for_its_reset_value() {
    let mut d = Design::new(&(plain() + &resets("!R", "!S")), &[3]);
    let value = constant(&mut d.ctx, d.body, 3, 0b100);
    let input = d.arg(2);
    let q = d.with_reset(input, value, "active_low", "s");
    d.finish(&[q]);
    assert_eq!(d.map(), 3);
    let expected = [
        ("dffr", "s_reg_0"),
        ("dffr", "s_reg_1"),
        ("dffs", "s_reg_2"),
    ];
    assert_eq!(d.cells(), pairs(&expected));
    for (bit, cell) in (0..).zip(d.all::<CellOp>()) {
        let nets = d.operands(&cell);
        assert_eq!((nets[0], nets[2]), (d.arg(1), d.arg(0)), "reset and clock");
        let def = nets[1].defining_op().unwrap();
        let extract = Operation::get_op::<ExtractOp>(def, &d.ctx).unwrap();
        assert_eq!(extract.val(&d.ctx), d.arg(2));
        assert_eq!(extract.low_bit(&d.ctx).unwrap(), index_attr(&d.ctx, bit));
    }
    // The output is a word again, with bit 0 last.
    let out = d.operands(&d.all::<ConcatOp>()[0]);
    let bits: Vec<Value> = d
        .all::<CellOp>()
        .iter()
        .map(|c| c.results(&d.ctx)[0])
        .collect();
    assert_eq!(out, bits.into_iter().rev().collect::<Vec<_>>());
}

#[test]
fn a_reset_of_the_other_polarity_is_inverted_once() {
    for (clear, preset, polarity) in [("!R", "!S", "active_high"), ("R", "S", "active_low")] {
        let mut d = Design::new(&resets(clear, preset), &[2]);
        let value = constant(&mut d.ctx, d.body, 2, 0b01);
        let input = d.arg(2);
        let a = d.with_reset(input, value, polarity, "a");
        let b = d.with_reset(input, value, polarity, "b");
        d.finish(&[a, b]);
        assert_eq!(d.map(), 4, "the inverter is not a flop");
        let (from, to) = (d.all::<FromResetOp>(), d.all::<ToResetOp>());
        assert_eq!((from.len(), to.len()), (1, 1));
        assert_eq!(d.operands(&from[0]), [d.arg(1)]);
        let cells = d.all::<CellOp>();
        assert_eq!(d.cells()[0], ("inv".into(), "in1_inv".into()));
        assert_eq!(d.operands(&cells[0]), [from[0].result(&d.ctx)]);
        assert_eq!(d.operands(&to[0]), cells[0].results(&d.ctx));
        for cell in &cells[1..] {
            assert_eq!(d.operands(cell)[0], to[0].result(&d.ctx));
        }
    }
}

#[test]
fn a_flop_of_the_right_polarity_is_preferred() {
    let small = flop("low", 1, "D", "clear : \"!R\";", R);
    let large = flop("high", 9, "D", "clear : \"R\";", R);
    let mut d = Design::new(&(small + &large), &[1]);
    let value = constant(&mut d.ctx, d.body, 1, 0);
    let input = d.arg(2);
    let q = d.with_reset(input, value, "active_high", "q");
    d.finish(&[q]);
    d.map();
    assert_eq!(d.cells(), pairs(&[("high", "q_reg")]));
}

#[test]
fn registers_may_read_each_other() {
    // a := b[1] ++ b[0], b := a, c := a ++ 1, and a[1] is an output too.
    let mut d = Design::new(&plain(), &[2]);
    let start = d.arg(2);
    let a = d.register(start, "a");
    let b = d.register(a, "b");
    let (i1, i3) = (int_ty(&d.ctx, 1), int_ty(&d.ctx, 3));
    let bit = |d: &mut Design, v, index| {
        let low = index_attr(&d.ctx, index);
        let bit = ExtractOp::new(&mut d.ctx, v, low, i1);
        d.append(&bit);
        bit.result(&d.ctx)
    };
    let (b0, b1, a1) = (bit(&mut d, b, 0), bit(&mut d, b, 1), bit(&mut d, a, 1));
    let i2 = int_ty(&d.ctx, 2);
    let swap = ConcatOp::new(&mut d.ctx, vec![b0, b1], i2);
    d.append(&swap);
    let swapped = swap.result(&d.ctx);
    let a_op = d.all::<CompRegOp>()[0].get_operation();
    Operation::replace_operand(a_op, &d.ctx, 1, swapped);
    let one = constant(&mut d.ctx, d.body, 1, 1);
    let wide = ConcatOp::new(&mut d.ctx, vec![a, one], i3);
    d.append(&wide);
    let wide = wide.result(&d.ctx);
    let c = d.register(wide, "c");
    // The word a is both an output of its own and part of a wider one.
    let both = ConcatOp::new(&mut d.ctx, vec![a, one], i3);
    d.append(&both);
    let both = both.result(&d.ctx);
    d.finish(&[a1, c, a, both]);
    assert_eq!(d.map(), 7);

    let cells = d.all::<CellOp>();
    let q = |i: usize| cells[i].results(&d.ctx)[0];
    let input = |i: usize| d.operands(&cells[i])[0];
    // The order is a, b, c. Bit 1 of a reads bit 0 of b.
    assert_eq!([input(0), input(1)], [q(3), q(2)]);
    assert_eq!([input(2), input(3)], [q(0), q(1)]);
    assert_eq!([input(5), input(6)], [q(0), q(1)]);
    let tie = d.all::<TieOp>();
    assert_eq!(tie.len(), 1);
    assert_eq!(input(4), tie[0].result(&d.ctx));
    assert!(tie[0].value(&d.ctx).unwrap());
    let out = d.operands(&d.all::<OutputOp>()[0]);
    assert_eq!(out[0], q(1));
    let word = |v: Value| {
        let op = v.defining_op().unwrap();
        d.operands(&Operation::get_op::<ConcatOp>(op, &d.ctx).unwrap())
    };
    assert_eq!(word(out[1]), [q(6), q(5), q(4)]);
    assert_eq!(word(out[2]), [q(1), q(0)]);
    assert_eq!(word(out[3])[..2], [q(1), q(0)]);
}

#[test]
fn instance_names_stay_unique() {
    let mut d = Design::new(&plain(), &[1]);
    let input = d.arg(2);
    let clock = d.arg(0);
    let def = d.library.cell(&d.ctx, "dff").unwrap();
    let nets = vec![input, clock];
    let cell = CellOp::new(&mut d.ctx, &d.library, &def, "q_reg", nets).unwrap();
    d.append(&cell);
    let (a, b) = (d.register(input, "q"), d.register(input, "q"));
    d.finish(&[a, b]);
    d.map();
    let names: Vec<String> = d.cells().into_iter().map(|(_, name)| name).collect();
    assert_eq!(names, ["q_reg", "q_reg_1", "q_reg_2"]);
}

#[test]
fn a_register_without_a_name_does_not_get_a_keyword() {
    let mut d = Design::new(&plain(), &[1]);
    let (clock, input, i1) = (d.arg(0), d.arg(2), d.arg(2).get_type(&d.ctx));
    let reg = CompRegOp::new(&mut d.ctx, clock, input, i1);
    d.append(&reg);
    let q = reg.result(&d.ctx);
    d.finish(&[q]);
    d.map();
    let names: Vec<String> = d.cells().into_iter().map(|(_, name)| name).collect();
    assert_eq!(names, ["flop"]);
}

#[test]
fn what_cannot_be_mapped_is_an_error() {
    let with = |cells: &str, polarity: &str, value: u128| {
        let mut d = Design::new(cells, &[1]);
        let value = constant(&mut d.ctx, d.body, 1, value);
        let input = d.arg(2);
        // A register that could be mapped comes first, and must stay.
        let p = d.register(input, "p");
        let q = d.with_reset(input, value, polarity, "q");
        d.finish(&[p, q]);
        d
    };
    let only_clear = plain() + &flop("dffr", 6, "D", "clear : \"!R\";", R);
    for (mut d, reason) in [
        (with(INVERTERS, "active_low", 0), "without a reset"),
        (with(&plain(), "active_low", 0), "asynchronous reset to 0"),
        (
            with(&only_clear, "active_low", 1),
            "asynchronous reset to 1",
        ),
        (with(&only_clear, "active_high", 0), "no inverter"),
    ] {
        let error = d.error();
        assert!(error.contains(reason), "expected '{reason}' in: {error}");
    }

    let mut d = Design::new(&(plain() + &resets("!R", "!S")), &[1]);
    let value = constant(&mut d.ctx, d.body, 1, 0);
    let (clock, reset, input) = (d.arg(0), d.arg(1), d.arg(2));
    let (i1, low) = (int_ty(&d.ctx, 1), "active_low".to_string());
    let reg = FirRegOp::new(&mut d.ctx, clock, input, reset, value, i1, false, low);
    d.append(&reg);
    let q = reg.result(&d.ctx);
    d.finish(&[q]);
    assert!(d.error().contains("lower_sync_resets"));
}

#[test]
fn a_falling_flop_does_not_replace_a_rising_register() {
    let falling = flop("dffn", 5, "D", "", "").replace("clocked_on : \"C\"", "clocked_on : \"!C\"");
    let mut d = Design::new(&falling, &[1]);
    let input = d.arg(2);
    let q = d.register(input, "q");
    d.finish(&[q]);
    assert!(d.error().contains("no flop"));
}

const GATES: &str = r#"
  cell (nand) { area : 2; pin (A) { direction : input; } pin (B) { direction : input; }
    pin (Y) { direction : output; function : "!(A & B)"; } }
"#;

/// A flop with scan pins, and one with an enable too.
fn scan(area: u32, next: &str, pins: &str) -> String {
    let scan = "pin (SI) { direction : input; nextstate_type : scan_in; }
        pin (SE) { direction : input; nextstate_type : scan_enable; }";
    let next = format!("({next}) & !SE | SI & SE");
    flop(
        &format!("scan{area}"),
        area,
        &next,
        "",
        &format!("{pins} {scan}"),
    )
}

impl Design {
    /// `enable ? data : state`, or its inverse, for a register that must exist already.
    fn hold(&mut self, enable: Literal, data: Literal, state: Literal, invert: bool) -> Value {
        let i1 = int_ty(&self.ctx, 1);
        let mut and = |literals: &[Literal]| {
            let node = AndInvOp::new(&mut self.ctx, literals, i1);
            node.get_operation().insert_at_back(self.body, &self.ctx);
            node.result(&self.ctx)
        };
        let off = (enable.0, !enable.1);
        let flip = |(v, inverted): Literal| (v, inverted != invert);
        let load = and(&[enable, flip(data)]);
        let keep = and(&[flip(state), off]);
        let both = and(&[(load, true), (keep, true)]);
        if invert { both } else { and(&[(both, true)]) }
    }

    /// A register whose input is set after it exists.
    fn state(&mut self, name: &str) -> (Value, Ptr<Operation>) {
        let q = self.register(self.arg(2), name);
        (q, q.defining_op().unwrap())
    }

    fn enables(&mut self, options: RegisterOptions) -> usize {
        let gates = GateSet::new(&self.ctx, &self.library);
        let (module, library) = (self.module, self.library);
        let count = map_enables(&mut self.ctx, &module, &library, &gates, options).unwrap();
        check_netlist(&self.ctx, &module, &[library], NetlistForm::Partial).unwrap();
        count
    }
}

/// Flops, an inverter and a NAND. A multiplexer takes 3 NANDs, and the inverse of the enable
/// does not count: 6.
fn with_enable(area: u32) -> String {
    let dffe = flop("dffe", area, "(D & E) | (IQ & !E)", "", E);
    flop("dff", 5, "D", "", "") + &dffe + INVERTERS + GATES
}

#[test]
fn a_register_that_keeps_its_value_gets_an_enable() {
    // Every polarity of the enable, the data and the multiplexer.
    for case in 0..8 {
        let (off, low, invert) = (case & 1 != 0, case & 2 != 0, case & 4 != 0);
        let mut d = Design::new(&with_enable(10), &[1, 1]);
        let (q, register) = d.state("count");
        let next = d.hold((d.arg(3), off), (d.arg(2), low), (q, false), invert);
        Operation::replace_operand(register, &d.ctx, 1, next);
        d.finish(&[q]);
        assert_eq!(d.enables(RegisterOptions::default()), 1, "{case}");
        assert_eq!(d.cells(), pairs(&[("dffe", "count_reg")]));
        // At most the inverses of the data and of the enable are left.
        let inverses = usize::from(off) + usize::from(low);
        assert_eq!(d.all::<AndInvOp>().len(), inverses, "{case}");
        // The flop does what the register did.
        let text = |v: Value| match v.defining_op() {
            Some(op) => {
                let node = Operation::get_op::<AndInvOp>(op, &d.ctx).unwrap();
                let [(v, inverted)] = node.literals(&d.ctx).unwrap()[..] else {
                    panic!("not a literal");
                };
                (v, inverted)
            }
            None => (v, false),
        };
        let cell = d.all::<CellOp>().remove(0);
        let nets: Vec<Literal> = d.operands(&cell).into_iter().map(text).collect();
        assert!(nets.contains(&(d.arg(2), low)) && nets.contains(&(d.arg(3), off)));
        assert_eq!(d.map(), 0);
    }
}

#[test]
fn an_enable_is_used_only_where_it_makes_the_area_smaller() {
    // 5 for the flop and 6 for the multiplexer.
    for (area, count) in [(10, 1), (11, 0), (12, 0)] {
        let mut d = Design::new(&with_enable(area), &[1, 1]);
        let (q, register) = d.state("q");
        let next = d.hold((d.arg(3), false), (d.arg(2), false), (q, false), false);
        Operation::replace_operand(register, &d.ctx, 1, next);
        d.finish(&[q]);
        assert_eq!(d.enables(RegisterOptions::default()), count, "{area}");
    }
}

#[test]
fn a_multiplexer_that_is_needed_or_different_stays() {
    for case in 0..4 {
        let mut d = Design::new(&with_enable(10), &[1, 1]);
        let (q, register) = d.state("q");
        let (data, enable) = ((d.arg(2), false), (d.arg(3), false));
        let next = match case {
            // Something else reads it, it keeps the inverse, or another register.
            0 => d.hold(enable, data, (q, false), false),
            1 => d.hold(enable, data, (q, true), false),
            2 => {
                let (other, _) = d.state("other");
                d.hold(enable, data, (other, false), false)
            }
            _ => d.arg(2),
        };
        Operation::replace_operand(register, &d.ctx, 1, next);
        let outputs = if case == 0 { vec![q, next] } else { vec![q] };
        d.finish(&outputs);
        assert_eq!(d.enables(RegisterOptions::default()), 0, "{case}");
    }
}

#[test]
fn registers_with_enables_can_feed_each_other() {
    // A shift register, whose bits are replaced one after the other. Also with a register
    // that is the enable of the next, and with bits of one word.
    let mut d = Design::new(&with_enable(10), &[1, 1]);
    let enable = (d.arg(3), false);
    let (first, a) = d.state("first");
    let (second, b) = d.state("second");
    let (third, c) = d.state("third");
    let next = d.hold(enable, (d.arg(2), false), (first, false), false);
    Operation::replace_operand(a, &d.ctx, 1, next);
    let next = d.hold(enable, (first, true), (second, false), false);
    Operation::replace_operand(b, &d.ctx, 1, next);
    let next = d.hold((first, false), (second, false), (third, false), false);
    Operation::replace_operand(c, &d.ctx, 1, next);
    d.finish(&[third]);
    assert_eq!(d.enables(RegisterOptions::default()), 3);
    let cells = d.all::<CellOp>();
    let state = |cell: &CellOp| cell.get_operation().deref(&d.ctx).get_result(0);
    let [first, second, third] = cells[..] else {
        panic!("three flops");
    };
    let nets = d.operands(&third);
    assert!(nets.contains(&state(&first)) && nets.contains(&state(&second)));
}

#[test]
fn the_bits_of_a_word_with_enables_can_shift() {
    let mut d = Design::new(&with_enable(10), &[1, 1, 2]);
    let q = d.register(d.arg(4), "shift");
    let register = q.defining_op().unwrap();
    let i1 = int_ty(&d.ctx, 1);
    let mut bits = vec![];
    for bit in 0..2 {
        let bit = index_attr(&d.ctx, bit);
        let bit = ExtractOp::new(&mut d.ctx, q, bit, i1);
        d.append(&bit);
        bits.push((bit.result(&d.ctx), false));
    }
    let enable = (d.arg(3), false);
    let low = d.hold(enable, (d.arg(2), false), bits[0], false);
    let high = d.hold(enable, bits[0], bits[1], false);
    let ty = int_ty(&d.ctx, 2);
    let word = ConcatOp::new(&mut d.ctx, vec![high, low], ty);
    d.append(&word);
    Operation::replace_operand(register, &d.ctx, 1, word.result(&d.ctx));
    d.finish(&[q]);
    assert_eq!(d.enables(RegisterOptions::default()), 2);
    let cells = d.all::<CellOp>();
    let low = cells[0].get_operation().deref(&d.ctx).get_result(0);
    assert!(d.operands(&cells[1]).contains(&low));
}

#[test]
fn a_word_can_have_both_kinds_of_flops() {
    let mut d = Design::new(&with_enable(10), &[1, 1, 2]);
    let (q, register) = {
        let q = d.register(d.arg(4), "count");
        (q, q.defining_op().unwrap())
    };
    let i1 = int_ty(&d.ctx, 1);
    let low = index_attr(&d.ctx, 1);
    let high = ExtractOp::new(&mut d.ctx, q, low, i1);
    d.append(&high);
    let state = (high.result(&d.ctx), false);
    let next = d.hold((d.arg(3), false), (d.arg(2), false), state, false);
    let ty = int_ty(&d.ctx, 2);
    let bits = vec![next, d.arg(2)];
    let word = ConcatOp::new(&mut d.ctx, bits, ty);
    d.append(&word);
    Operation::replace_operand(register, &d.ctx, 1, word.result(&d.ctx));
    d.finish(&[q]);
    assert_eq!(d.enables(RegisterOptions::default()), 1);
    let expected = [("dff", "count_reg_0"), ("dffe", "count_reg_1")];
    assert_eq!(d.cells(), pairs(&expected));
}

#[test]
fn scan_flops_are_used_when_asked_for_and_their_pins_are_tied() {
    let cells = flop("dff", 5, "D", "", "") + &scan(7, "D", "");
    let cells = cells + &scan(9, "(D & E) | (IQ & !E)", E) + INVERTERS + GATES;
    let options = RegisterOptions { scan: true };
    let mut d = Design::new(&cells, &[1, 1]);
    let (q, register) = d.state("q");
    let next = d.hold((d.arg(3), false), (d.arg(2), false), (q, false), false);
    Operation::replace_operand(register, &d.ctx, 1, next);
    let p = d.register(d.arg(2), "p");
    d.finish(&[q, p]);
    assert_eq!(d.enables(options), 1);
    let (module, library) = (d.module, d.library);
    assert_eq!(
        map_registers_with(&mut d.ctx, &module, &library, options).unwrap(),
        1
    );
    assert_eq!(d.cells(), pairs(&[("scan9", "q_reg"), ("scan7", "p_reg")]));
    for cell in d.all::<CellOp>() {
        let ties = d
            .operands(&cell)
            .into_iter()
            .filter_map(|v| v.defining_op());
        let ties = ties.filter_map(|op| Operation::get_op::<TieOp>(op, &d.ctx));
        let ties: Vec<bool> = ties.map(|t| t.value(&d.ctx).unwrap()).collect();
        assert_eq!(ties, [false, false]);
    }
}

const GATE: &str = "cell (NAME) { area : AREA; clock_gating_integrated_cell : \"TYPE\";
    pin (CK) { direction : input; clock : true; clock_gate_clock_pin : true; }
    pin (EN) { direction : input; clock_gate_enable_pin : true; } TEST
    pin (GCK) { direction : output; clock_gate_out_pin : true; } }\n";

fn gate(name: &str, area: &str, test: &str) -> String {
    let kind = if test.is_empty() {
        "latch_posedge"
    } else {
        "latch_posedge_precontrol"
    };
    let gate = GATE.replace("NAME", name).replace("AREA", area);
    gate.replace("TYPE", kind).replace("TEST", test)
}

#[test]
fn a_clock_gate_is_a_cell_and_comes_back() {
    let test = "pin (TE) { direction : input; clock_gate_test_pin : true; }";
    for cells in [gate("icg", "4", ""), gate("icg", "4", test)] {
        let cells = plain() + &gate("icg_big", "9", "") + &cells;
        let mut d = Design::new(&cells, &[1, 1]);
        let (clock, ty) = (d.arg(0), d.arg(0).get_type(&d.ctx));
        let (data, enable) = (d.arg(2), d.arg(3));
        let gated = ClockGateOp::new(&mut d.ctx, clock, enable, ty);
        d.append(&gated);
        let gated = d.name(gated.result(&d.ctx), "slow");
        let i1 = int_ty(&d.ctx, 1);
        let q = CompRegOp::new(&mut d.ctx, gated, data, i1);
        d.append(&q);
        let q = d.name(q.result(&d.ctx), "q");
        d.finish(&[q]);
        let (module, library) = (d.module, d.library);
        assert_eq!(map_clock_gates(&mut d.ctx, &module, &library).unwrap(), 1);
        assert_eq!(d.map(), 1);
        assert_eq!(d.cells(), pairs(&[("icg", "slow_gate"), ("dff", "q_reg")]));
        // The flop is on the gated clock.
        let [gate, flop] = d.all::<CellOp>()[..] else {
            panic!("two cells");
        };
        let gated = gate.get_operation().deref(&d.ctx).get_result(0);
        assert!(d.operands(&flop).contains(&gated));
        expand_cells(&mut d.ctx, &module, &[library]).unwrap();
        let [gate] = d.all::<ClockGateOp>()[..] else {
            panic!("one clock gate");
        };
        assert_eq!(d.operands(&gate), [d.arg(0), d.arg(3)]);
    }
}

#[test]
fn a_clock_gate_never_becomes_logic() {
    let mut d = Design::new(&plain(), &[1]);
    let (clock, ty) = (d.arg(0), d.arg(0).get_type(&d.ctx));
    let enable = d.arg(2);
    let gated = ClockGateOp::new(&mut d.ctx, clock, enable, ty);
    d.append(&gated);
    d.finish(&[d.arg(2)]);
    let (module, library) = (d.module, d.library);
    let error = map_clock_gates(&mut d.ctx, &module, &library).unwrap_err();
    assert!(error.disp(&d.ctx).to_string().contains("no clock gate"));
    assert_eq!(d.all::<ClockGateOp>().len(), 1);
}
