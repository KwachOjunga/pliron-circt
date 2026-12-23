//! Tests of the Verilog netlist.

use pliron::{
    basic_block::BasicBlock,
    builtin::op_interfaces::SymbolOpInterface,
    context::{Context, Ptr},
    location::Location,
    op::Op,
    printable::Printable,
    r#type::TypeHandle,
    value::Value,
};

use super::{verilog_names::identifier, *};
use crate::{
    comb::{ConcatOp, ExtractOp},
    hw::{ExternModuleOp, InstanceOp, ModuleOp, ModuleType, OutputOp},
    seq::{ClockType, FromResetOp, ResetType},
    synth::builder::index_attr,
    test_support::{arg, context, int_ty},
};

const LIBERTY: &str = r#"library (l) {
  cell (inv) { area : 1; pin (A) { direction : input; }
    pin (Y) { direction : output; function : "!A"; } }
  cell (half) { area : 1; pin (A) { direction : input; } pin (B) { direction : input; }
    pin (S) { direction : output; function : "A ^ B"; }
    pin (CO) { direction : output; function : "A & B"; } }
  cell (tie) { area : 1;
    pin (HI) { direction : output; function : "1"; }
    pin (LO) { direction : output; function : "0"; } }
  cell (dffr) { area : 5; ff (IQ, IQN) { clocked_on : "C"; next_state : "D"; clear : "!R"; }
    pin (C) { direction : input; clock : true; } pin (D) { direction : input; }
    pin (R) { direction : input; }
    pin (Q) { direction : output; function : "IQ"; } }
}"#;

struct Design {
    ctx: Context,
    libraries: Vec<LibraryOp>,
    modules: Vec<ModuleOp>,
    externs: Vec<ExternModuleOp>,
    body: Ptr<BasicBlock>,
}

/// A bit, a clock, a reset or a word.
#[derive(Clone, Copy)]
enum Port {
    Clock,
    Reset,
    Bits(u32),
}
use Port::{Bits, Clock, Reset};

fn signature(
    ctx: &mut Context,
    inputs: &[(&str, Port)],
    outputs: &[(&str, Port)],
) -> pliron::r#type::TypedHandle<ModuleType> {
    let ty = |ctx: &Context, port: Port| -> TypeHandle {
        match port {
            Clock => ClockType::get(ctx).into(),
            Reset => ResetType::get(ctx).into(),
            Bits(width) => int_ty(ctx, width),
        }
    };
    let inputs: Vec<_> = inputs.iter().map(|(n, p)| (*n, ty(ctx, *p))).collect();
    let outputs: Vec<_> = outputs.iter().map(|(n, p)| (*n, ty(ctx, *p))).collect();
    ModuleType::from_ports(ctx, &inputs, &outputs).unwrap()
}

impl Design {
    fn new(name: &str, inputs: &[(&str, Port)], outputs: &[(&str, Port)]) -> Self {
        let mut ctx = context();
        let library = read_liberty(&mut ctx, "cells".try_into().unwrap(), LIBERTY);
        let library = library.unwrap().library;
        let ports = signature(&mut ctx, inputs, outputs);
        let module = ModuleOp::new(&mut ctx, name.try_into().unwrap(), ports);
        let body = module.get_body(&ctx);
        Design {
            ctx,
            libraries: vec![library],
            modules: vec![module],
            externs: vec![],
            body,
        }
    }

    /// Continue with another module.
    fn next(&mut self, name: &str, inputs: &[(&str, Port)], outputs: &[(&str, Port)]) {
        let ports = signature(&mut self.ctx, inputs, outputs);
        let module = ModuleOp::new(&mut self.ctx, name.try_into().unwrap(), ports);
        self.body = module.get_body(&self.ctx);
        self.modules.push(module);
    }

    fn arg(&self, index: usize) -> Value {
        arg(&self.ctx, self.body, index)
    }

    fn append(&self, op: &impl Op) {
        op.get_operation().insert_at_back(self.body, &self.ctx);
    }

    fn cell(&mut self, kind: &str, name: &str, nets: &[Value]) -> Vec<Value> {
        let library = self.libraries[0];
        let def = library.cell(&self.ctx, kind).unwrap();
        let cell = CellOp::new(&mut self.ctx, &library, &def, name, nets.to_vec()).unwrap();
        self.append(&cell);
        cell.results(&self.ctx)
    }

    fn instance(&mut self, of: &str, name: &str, nets: &[Value], width: u32) -> Value {
        let module: pliron::identifier::Identifier = of.try_into().unwrap();
        let ty = int_ty(&self.ctx, width);
        let name = name.to_string().into();
        let instance = InstanceOp::new(&mut self.ctx, name, module.into(), nets.to_vec(), vec![ty]);
        self.append(&instance);
        instance.results(&self.ctx)[0]
    }

    fn extract(&mut self, word: Value, low: u32, width: u32) -> Value {
        let (low, ty) = (index_attr(&self.ctx, low), int_ty(&self.ctx, width));
        let bits = ExtractOp::new(&mut self.ctx, word, low, ty);
        self.append(&bits);
        bits.result(&self.ctx)
    }

    /// The first of `bits` is the highest.
    fn concat(&mut self, bits: &[Value], width: u32) -> Value {
        let ty = int_ty(&self.ctx, width);
        let word = ConcatOp::new(&mut self.ctx, bits.to_vec(), ty);
        self.append(&word);
        word.result(&self.ctx)
    }

    fn finish(&mut self, outputs: &[Value]) {
        let out = OutputOp::new(&mut self.ctx, outputs.to_vec());
        self.append(&out);
    }

    fn name(&self, net: Value, name: &str) {
        net.set_name(&self.ctx, Some(name.try_into().unwrap()));
    }

    fn text(&self) -> String {
        let text = write_verilog(&self.ctx, &self.modules, &self.externs, &self.libraries);
        text.unwrap_or_else(|e| panic!("{}", e.disp(&self.ctx)))
    }

    #[track_caller]
    fn assert_error(&self, reason: &str) {
        let text = write_verilog(&self.ctx, &self.modules, &self.externs, &self.libraries);
        let error = text.expect_err(reason).disp(&self.ctx).to_string();
        assert!(error.contains(reason), "expected '{reason}' in: {error}");
    }
}

#[test]
fn a_netlist_has_ports_wires_and_instances() {
    let mut d = Design::new(
        "top",
        &[("clk", Clock), ("rst_n", Reset), ("d", Bits(2))],
        &[("q", Bits(2)), ("one", Bits(1))],
    );
    let (d0, d1) = (d.arg(2), d.arg(2));
    let (d0, d1) = (d.extract(d0, 0, 1), d.extract(d1, 1, 1));
    let sum = d.cell("half", "u0", &[d1, d0]);
    let inverted = d.cell("inv", "u1", &[sum[0]])[0];
    let (clk, rst) = (d.arg(0), d.arg(1));
    let low = d.cell("dffr", "q_reg_0", &[clk, inverted, rst])[0];
    let high = d.cell("dffr", "q_reg_1", &[clk, low, rst])[0];
    d.name(inverted, "next");
    let tie = TieOp::new(&mut d.ctx, true);
    let cell = CellRefAttr {
        library: "cells".try_into().unwrap(),
        cell: "tie".try_into().unwrap(),
    };
    tie.map(&d.ctx, cell, "tie_high");
    d.append(&tie);
    let one = tie.result(&d.ctx);
    let q = d.concat(&[high, low], 2);
    d.finish(&[q, one]);
    // The carry is open, and so is the low output of the tie.
    let expected = "\
module top (
  input clk,
  input rst_n,
  input [1:0] d,
  output [1:0] q,
  output one
);
  wire n0;
  wire next;
  half u0 (.A(d[1]), .B(d[0]), .S(n0), .CO());
  inv u1 (.A(n0), .Y(next));
  dffr q_reg_0 (.C(clk), .D(next), .R(rst_n), .Q(q[0]));
  dffr q_reg_1 (.C(clk), .D(q[0]), .R(rst_n), .Q(q[1]));
  tie tie_high (.HI(one), .LO());
endmodule
";
    assert_eq!(d.text(), expected);
    assert_eq!(d.text(), expected, "the same every time");
}

#[test]
fn a_net_with_two_ports_has_an_assign() {
    // An input at an output, a reset as data, and one net at two outputs.
    let mut d = Design::new(
        "top",
        &[("a", Bits(1)), ("r", Reset)],
        &[("same", Bits(1)), ("reset", Bits(1)), ("y", Bits(2))],
    );
    let (a, r) = (d.arg(0), d.arg(1));
    let level = FromResetOp::new(&mut d.ctx, r);
    d.append(&level);
    let level = level.result(&d.ctx);
    let y = d.cell("inv", "u0", &[a])[0];
    let word = d.concat(&[y, y], 2);
    d.finish(&[a, level, word]);
    let text = d.text();
    let body: Vec<&str> = text.lines().skip_while(|l| *l != ");").skip(1).collect();
    assert_eq!(
        body,
        [
            "  wire n0;",
            "  inv u0 (.A(a), .Y(n0));",
            "  assign same = a;",
            "  assign reset = r;",
            "  assign y[0] = n0;",
            "  assign y[1] = n0;",
            "endmodule",
        ]
    );
}

#[test]
fn words_at_instances_are_made_of_bits() {
    let mut d = Design::new("child", &[("x", Bits(3))], &[("y", Bits(3))]);
    let x = d.arg(0);
    d.finish(&[x]);
    let ports = signature(&mut d.ctx, &[("x", Bits(3))], &[("y", Bits(3))]);
    let name = "macro_block".try_into().unwrap();
    d.externs.push(ExternModuleOp::new(&mut d.ctx, name, ports));

    d.next("top", &[("a", Bits(4))], &[("z", Bits(1))]);
    let a = d.arg(0);
    let (high, low) = (d.extract(a, 2, 2), d.extract(a, 0, 1));
    let word = d.concat(&[high, low], 3);
    let first = d.instance("child", "i0", &[word], 3);
    let second = d.instance("macro_block", "i1", &[first], 3);
    d.name(first, "mid");
    d.instance("child", "i2", &[second], 3);
    let bit = d.extract(second, 1, 1);
    d.finish(&[bit]);
    let text = d.text();
    assert!(text.starts_with("module child (\n  input [2:0] x,\n  output [2:0] y\n);\n"));
    assert!(text.contains("  assign y[2] = x[2];\n"));
    assert!(!text.contains("module macro_block"), "it is only used");
    let instances: Vec<&str> = text.lines().filter(|l| l.contains(" i")).collect();
    assert_eq!(
        instances[instances.len() - 3..],
        [
            "  child i0 (.x({a[3], a[2], a[0]}), .y({mid_2, mid_1, mid_0}));",
            "  macro_block i1 (.x({mid_2, mid_1, mid_0}), .y({n1, z, n0}));",
            "  child i2 (.x({n1, z, n0}), .y());",
        ]
    );
}

#[test]
fn a_module_may_have_no_ports() {
    let mut d = Design::new("empty", &[], &[]);
    d.finish(&[]);
    assert_eq!(d.text(), "module empty ();\nendmodule\n");
}

#[test]
fn names_do_not_clash() {
    let mut d = Design::new("top", &[("n0", Bits(1)), ("a", Bits(1))], &[]);
    let n0 = d.arg(0);
    let x = d.cell("inv", "n1", &[n0])[0];
    let y = d.cell("inv", "u1", &[x])[0];
    let z = d.cell("inv", "u2", &[y])[0];
    d.cell("inv", "u3", &[z]);
    d.name(y, "a");
    d.name(z, "u1");
    d.finish(&[]);
    let text = d.text();
    let wires: Vec<&str> = text.lines().filter(|l| l.contains("wire")).collect();
    // n0 is a port, and n1 an instance.
    assert_eq!(wires, ["  wire n2;", "  wire a_1;", "  wire u1_1;"]);
}

#[test]
fn an_instance_with_the_name_of_a_port_is_an_error() {
    let mut d = Design::new("top", &[("a", Bits(1))], &[]);
    let a = d.arg(0);
    d.cell("inv", "a", &[a]);
    d.finish(&[]);
    d.assert_error("instance 'a' has the name of a port");
}

#[test]
fn mappers_avoid_the_names_of_ports() {
    let mut d = Design::new("top", &[("u0", Bits(1))], &[("tie_low", Bits(1))]);
    let tie = TieOp::new(&mut d.ctx, false);
    d.append(&tie);
    let zero = tie.result(&d.ctx);
    d.finish(&[zero]);
    map_ties(&mut d.ctx, &d.modules[0], &d.libraries[0]).unwrap();
    assert!(d.text().contains("  tie tie_low_1 (.HI(), .LO(tie_low));"));
    let mut names = super::names::InstanceNames::new(&d.ctx, &d.modules[0]);
    assert_eq!(names.next(), "u1");
}

/// No name can add anything to the netlist (audit finding C9).
#[test]
fn a_name_cannot_inject_verilog() {
    // The space would end an escaped name.
    let attacks = [
        "u0 (); evil e",
        "u0(.A(a));endmodule module evil();//\n",
        "u\t0",
        "u0\r",
        "",
        "naïve",
        "u0\u{a0}x",
        "u0\0",
    ];
    for name in attacks {
        assert!(identifier(name, &Location::Unknown).is_err(), "{name:?}");
        if name.is_empty() {
            // The verifier of netlist.cell rejects it before.
            continue;
        }
        let mut d = Design::new("top", &[("a", Bits(1))], &[]);
        let a = d.arg(0);
        d.cell("inv", name, &[a]);
        d.finish(&[]);
        d.assert_error("cannot be written in Verilog");
    }
    // Without a space, all of it is one name.
    for name in [
        "u0();evil",
        "u0//",
        "/*",
        "`include",
        "\\u0",
        "a[0]",
        "0",
        "$x",
        "\"",
        "u.v",
    ] {
        let mut d = Design::new("top", &[("a", Bits(1))], &[]);
        let a = d.arg(0);
        d.cell("inv", name, &[a]);
        d.finish(&[]);
        assert!(
            d.text()
                .contains(&format!("\n  inv \\{name}  (.A(a), .Y());\n"))
        );
    }
}

#[test]
fn reserved_words_are_escaped() {
    // Reserved in Verilog, and only in SystemVerilog.
    let mut d = Design::new("module", &[("reg", Bits(2))], &[("logic", Bits(1))]);
    let word = d.arg(0);
    let bit = d.extract(word, 1, 1);
    let x = d.cell("inv", "u$0", &[bit])[0];
    let y = d.cell("inv", "wire", &[x])[0];
    d.name(x, "do");
    d.finish(&[y]);
    let expected = "\
module \\module  (
  input [1:0] \\reg ,
  output \\logic \n);
  wire \\do ;
  inv u$0 (.A(\\reg [1]), .Y(\\do ));
  inv \\wire  (.A(\\do ), .Y(\\logic ));
endmodule
";
    assert_eq!(d.text(), expected);
}

#[test]
fn a_definition_has_one_meaning() {
    // A module with the name of a cell that is used, and of one that is not.
    let mut d = Design::new("inv", &[("a", Bits(1))], &[]);
    let a = d.arg(0);
    d.cell("half", "u0", &[a, a]);
    d.finish(&[]);
    d.text();
    d.next("top", &[("a", Bits(1))], &[]);
    let a = d.arg(0);
    d.cell("inv", "u0", &[a]);
    d.finish(&[]);
    d.assert_error("the name 'inv' of a cell of @cells is also that of a module");

    // Two libraries with a cell of the same name.
    let mut d = Design::new("top", &[("a", Bits(1))], &[]);
    let a = d.arg(0);
    d.cell("inv", "u0", &[a]);
    let other = read_liberty(&mut d.ctx, "other".try_into().unwrap(), LIBERTY);
    d.libraries.insert(0, other.unwrap().library);
    d.cell("inv", "u1", &[a]);
    d.finish(&[]);
    assert_eq!(d.libraries[0].get_symbol_name(&d.ctx).as_ref(), "other");
    d.assert_error("the name 'inv' of a cell of @");
}

#[test]
fn only_a_complete_mapped_design_is_written() {
    let mut d = Design::new("top", &[("a", Bits(1))], &[]);
    let a = d.arg(0);
    d.instance("missing", "i0", &[a], 1);
    d.finish(&[]);
    d.assert_error("unknown module @missing");

    // Too many ports, a second definition, and a module in itself.
    let mut d = Design::new("child", &[("x", Bits(1))], &[("y", Bits(1))]);
    let x = d.arg(0);
    d.finish(&[x]);
    d.next("top", &[("a", Bits(1))], &[]);
    let a = d.arg(0);
    d.instance("child", "i0", &[a, a], 1);
    d.finish(&[]);
    d.assert_error("operand count (2)");
    d.modules.pop();
    d.modules.push(d.modules[0]);
    d.assert_error("@child is defined more than once");

    let mut d = Design::new("top", &[("a", Bits(1))], &[("y", Bits(1))]);
    let a = d.arg(0);
    let y = d.instance("top", "i0", &[a], 1);
    d.finish(&[y]);
    d.assert_error("module @top has an instance of itself");

    let mut d = Design::new("top", &[], &[("y", Bits(1))]);
    let tie = TieOp::new(&mut d.ctx, true);
    d.append(&tie);
    let y = tie.result(&d.ctx);
    d.finish(&[y]);
    d.assert_error("netlist.tie has no cell");
}
