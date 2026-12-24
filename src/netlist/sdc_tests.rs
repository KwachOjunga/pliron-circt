//! Tests of the timing constraints. That OpenSTA reads them is checked by
//! `tools/irsim/tests/sdc.rs`.

use pliron::{
    basic_block::BasicBlock,
    context::{Context, Ptr},
    location::Location,
    op::Op,
    printable::Printable,
    r#type::TypeHandle,
    value::Value,
};

use super::*;
use crate::{
    hw::{ModuleOp, ModuleType, OutputOp},
    seq::{ClockType, FromResetOp, ResetType, ToResetOp},
    test_support::{arg, context, int_ty},
};

const LIBERTY: &str = r#"library (l) {
  cell (buf) { area : 1; pin (A) { direction : input; }
    pin (Y) { direction : output; function : "A"; } }
  cell (and2) { area : 1; pin (A) { direction : input; } pin (B) { direction : input; }
    pin (Y) { direction : output; function : "A & B"; } }
  cell (dffr) { area : 5; ff (IQ, IQN) { clocked_on : "C"; next_state : "D"; clear : "!R"; }
    pin (C) { direction : input; clock : true; } pin (D) { direction : input; }
    pin (R) { direction : input; }
    pin (Q) { direction : output; function : "IQ"; } }
}"#;

struct Design {
    ctx: Context,
    library: LibraryOp,
    module: ModuleOp,
    body: Ptr<BasicBlock>,
}

impl Design {
    /// `c` is a clock, `r` a reset, `b` a bit, and `w` a word of two bits.
    fn new(inputs: &[(&str, char)]) -> Self {
        let mut ctx = context();
        let library = read_liberty(&mut ctx, "cells".try_into().unwrap(), LIBERTY);
        let library = library.unwrap().library;
        let ty = |kind| -> TypeHandle {
            match kind {
                'c' => ClockType::get(&ctx).into(),
                'r' => ResetType::get(&ctx).into(),
                'b' => int_ty(&ctx, 1),
                _ => int_ty(&ctx, 2),
            }
        };
        let inputs: Vec<_> = inputs.iter().map(|(n, k)| (*n, ty(*k))).collect();
        let outputs = [("q", int_ty(&ctx, 1))];
        let ports = ModuleType::from_ports(&ctx, &inputs, &outputs).unwrap();
        let module = ModuleOp::new(&mut ctx, "top".try_into().unwrap(), ports);
        let body = module.get_body(&ctx);
        Design {
            ctx,
            library,
            module,
            body,
        }
    }

    fn arg(&self, index: usize) -> Value {
        arg(&self.ctx, self.body, index)
    }

    fn cell(&mut self, kind: &str, name: &str, nets: &[Value]) -> Value {
        let def = self.library.cell(&self.ctx, kind).unwrap();
        let cell = CellOp::new(&mut self.ctx, &self.library, &def, name, nets.to_vec()).unwrap();
        cell.get_operation().insert_at_back(self.body, &self.ctx);
        cell.results(&self.ctx)[0]
    }

    fn reset(&mut self, level: Value) -> Value {
        let op = ToResetOp::new(&mut self.ctx, level);
        op.get_operation().insert_at_back(self.body, &self.ctx);
        op.result(&self.ctx)
    }

    fn finish(&mut self, output: Value) {
        let out = OutputOp::new(&mut self.ctx, vec![output]);
        out.get_operation().insert_at_back(self.body, &self.ctx);
    }

    fn sdc(&self, periods: &[(&str, u64)], io_delay_percent: u8) -> Result<String, String> {
        let clocks = periods.iter().map(|(port, period_ps)| ClockPeriod {
            port: port.to_string(),
            period_ps: *period_ps,
        });
        let timing = Timing {
            clocks: clocks.collect(),
            io_delay_percent,
        };
        write_sdc(&self.ctx, &self.module, &[self.library], &timing)
            .map_err(|e| e.disp(&self.ctx).to_string())
    }

    #[track_caller]
    fn assert_error(&self, periods: &[(&str, u64)], percent: u8, reason: &str) {
        let error = self.sdc(periods, percent).unwrap_err();
        assert!(error.contains(reason), "expected '{reason}' in: {error}");
    }
}

/// Inputs `clk`, `rst_n` and `d`, one flop, and a buffer in front of its reset.
fn one_flop() -> Design {
    let mut d = Design::new(&[("clk", 'c'), ("rst_n", 'r'), ("d", 'b')]);
    let reset = d.arg(1);
    let level = FromResetOp::new(&mut d.ctx, reset);
    level.get_operation().insert_at_back(d.body, &d.ctx);
    let level = d.cell("buf", "u0", &[level.result(&d.ctx)]);
    let reset = d.reset(level);
    let q = d.cell("dffr", "q_reg", &[d.arg(0), d.arg(2), reset]);
    d.finish(q);
    d
}

#[test]
fn a_clock_delays_and_a_false_path() {
    let expected = "\
# Timing constraints of top.
set_units -time ns
create_clock -name {clk} -period 1.105 [get_ports {clk}]
set_input_delay 0.221 -clock {clk} [all_inputs -no_clocks]
set_output_delay 0.221 -clock {clk} [all_outputs]
set_false_path -from [get_ports {rst_n}]
";
    assert_eq!(one_flop().sdc(&[("clk", 1105)], 20).unwrap(), expected);
}

#[test]
fn a_reset_that_is_also_logic_stays_timed() {
    let mut d = Design::new(&[("clk", 'c'), ("rst", 'b'), ("en", 'b')]);
    let (rst, en) = (d.arg(1), d.arg(2));
    // `en` only gates the reset, and `rst` is data as well.
    let gated = d.cell("and2", "u0", &[rst, en]);
    let data = d.cell("buf", "u1", &[rst]);
    let reset = d.reset(gated);
    let q = d.cell("dffr", "q_reg", &[d.arg(0), data, reset]);
    d.finish(q);
    let text = d.sdc(&[("clk", 1000)], 0).unwrap();
    assert!(
        text.contains("set_false_path -from [get_ports {en}]"),
        "{text}"
    );
    assert!(!text.contains("{rst}"), "{text}");
    assert!(
        text.contains("# rst is an asynchronous reset and also"),
        "{text}"
    );
}

#[test]
fn each_of_several_clocks_has_its_own_delays() {
    let mut d = Design::new(&[("a", 'c'), ("rst_n", 'r'), ("b", 'c'), ("d", 'b')]);
    let first = d.cell("dffr", "r0", &[d.arg(0), d.arg(3), d.arg(1)]);
    let second = d.cell("dffr", "r1", &[d.arg(2), first, d.arg(1)]);
    d.finish(second);
    let text = d.sdc(&[("b", 3000), ("a", 2000)], 10).unwrap();
    for line in [
        "create_clock -name {a} -period 2.000 [get_ports {a}]",
        "create_clock -name {b} -period 3.000 [get_ports {b}]",
        "set_input_delay 0.200 -clock {a} [all_inputs -no_clocks]",
        "set_input_delay 0.300 -clock {b} -add_delay [all_inputs -no_clocks]",
        "set_output_delay 0.300 -clock {b} -add_delay [all_outputs]",
    ] {
        assert!(text.contains(line), "{line} in:\n{text}");
    }
}

#[test]
fn wrong_timing_is_an_error() {
    let d = one_flop();
    d.assert_error(&[], 20, "'clk' needs exactly one period");
    d.assert_error(
        &[("clk", 1), ("clk", 2)],
        20,
        "'clk' needs exactly one period",
    );
    d.assert_error(&[("clk", 0)], 20, "a period of 0");
    d.assert_error(&[("clk", 1), ("d", 1)], 20, "no clock port 'd'");
    d.assert_error(&[("clk", 1)], 100, "leaves no time");

    let mut d = Design::new(&[("d", 'b')]);
    let q = d.cell("buf", "u0", &[d.arg(0)]);
    d.finish(q);
    d.assert_error(&[], 20, "without a clock port");
}

#[test]
fn a_port_name_cannot_inject_tcl() {
    for name in ["c*", "c[0]", "c} ; exit ; {", "$c", "c\n", "0c", ""] {
        assert!(sdc::plain(name, &Location::Unknown).is_err(), "{name:?}");
    }
}
