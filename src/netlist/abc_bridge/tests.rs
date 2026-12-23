//! Tests of the bridge without ABC: the text that it would write is given.
//! `tools/irsim/tests/map.rs` runs the real one.

use pliron::{
    basic_block::BasicBlock,
    builtin::attributes::IdentifierAttr,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    printable::Printable,
    value::Value,
};

use super::{super::*, *};
use crate::{
    comb::{ConcatOp, ExtractOp},
    hw::OutputOp,
    seq::{ClockType, CompRegOp},
    synth::{AigLit, AndInvOp, builder::index_attr},
    test_support::{arg, constant, context, int_ty, module},
};

const LIBERTY: &str = r#"library (l) {
  cell (inv) { pin (A) { direction : input; } pin (Y) { direction : output; function : "!A"; } }
  cell (buf) { pin (A) { direction : input; } pin (X) { direction : output; function : "A"; } }
  cell (nand2) {
    pin (B) { direction : input; } pin (A) { direction : input; }
    pin (Y) { direction : output; function : "!(A & B)"; }
  }
  cell (ha) {
    pin (A) { direction : input; } pin (B) { direction : input; }
    pin (C) { direction : output; function : "A & B"; }
    pin (S) { direction : output; function : "(A & !B) | (!A & B)"; }
  }
  cell (bad) { dont_use : true;
    pin (A) { direction : input; } pin (Y) { direction : output; function : "!A"; } }
  cell (dff) { ff (IQ, IQN) { clocked_on : "C"; next_state : "D"; }
    pin (C) { direction : input; clock : true; } pin (D) { direction : input; }
    pin (Q) { direction : output; function : "IQ"; } }
}"#;

struct Design {
    ctx: Context,
    library: LibraryOp,
    module: ModuleOp,
    body: Ptr<BasicBlock>,
}

impl Design {
    /// A module with inputs of these widths, after a clock.
    fn new(widths: &[u32]) -> Self {
        let mut ctx = context();
        let name = "cells".try_into().unwrap();
        let library = read_liberty(&mut ctx, name, LIBERTY).unwrap().library;
        let mut types = vec![ClockType::get(&ctx).into()];
        types.extend(widths.iter().map(|w| int_ty(&ctx, *w)));
        let (module, body) = module(&mut ctx, "top", types);
        Design {
            ctx,
            library,
            module,
            body,
        }
    }

    fn append(&self, op: &impl Op) {
        op.get_operation().insert_at_back(self.body, &self.ctx);
    }

    fn arg(&self, index: usize) -> Value {
        arg(&self.ctx, self.body, index)
    }

    fn node(&mut self, literals: &[(Value, bool)]) -> Value {
        let i1 = int_ty(&self.ctx, 1);
        let node = AndInvOp::new(&mut self.ctx, literals, i1);
        self.append(&node);
        node.result(&self.ctx)
    }

    fn bit(&mut self, word: Value, index: u32) -> Value {
        let low = index_attr(&self.ctx, index);
        let i1 = int_ty(&self.ctx, 1);
        let bit = ExtractOp::new(&mut self.ctx, word, low, i1);
        self.append(&bit);
        bit.result(&self.ctx)
    }

    fn finish(&mut self, outputs: &[Value]) {
        let out = OutputOp::new(&mut self.ctx, outputs.to_vec());
        self.append(&out);
        self.module.declare_numbered_outputs(&self.ctx).unwrap();
    }

    fn outputs(&self) -> Vec<Value> {
        let last = self.body.deref(&self.ctx).get_tail().unwrap();
        last.deref(&self.ctx).operands().collect()
    }

    /// Map with these lines, and check the result.
    fn map(&mut self, gates: &str) -> usize {
        let text = format!(".model m\n{gates}\n.end\n");
        let count = map_with(&mut self.ctx, &self.module, &self.library, |_| Ok(text)).unwrap();
        self.check();
        count
    }

    /// Map a module for which ABC has nothing to do.
    fn map_without_abc(&mut self) {
        let abc = |_: &Aig| panic!("ABC is not needed");
        let count = map_with(&mut self.ctx, &self.module, &self.library, abc).unwrap();
        assert_eq!(count, 0);
        self.check();
    }

    fn check(&self) {
        let libraries = [self.library];
        check_netlist(&self.ctx, &self.module, &libraries, NetlistForm::Partial).unwrap();
        for op in self.body.deref(&self.ctx).iter(&self.ctx) {
            assert!(!Operation::is_op::<AndInvOp>(op, &self.ctx));
        }
    }

    fn cell(&self, v: Value) -> CellOp {
        Operation::get_op::<CellOp>(v.defining_op().unwrap(), &self.ctx).unwrap()
    }

    fn cell_name(&self, v: Value) -> String {
        self.cell(v).cell(&self.ctx).unwrap().cell.into()
    }

    fn operands(&self, cell: &CellOp) -> Vec<Value> {
        let op = cell.get_operation().deref(&self.ctx);
        op.operands().collect()
    }
}

/// `!(a & b)`, with `a` and `b` as inputs.
fn nand() -> Design {
    let mut d = Design::new(&[1, 1]);
    let (a, b) = (d.arg(1), d.arg(2));
    let and = d.node(&[(a, false), (b, false)]);
    let y = d.node(&[(and, true)]);
    d.finish(&[y]);
    d
}

#[test]
fn nets_follow_the_names_of_the_pins() {
    // The library has B before A, and ABC may write the pins in any order.
    for pins in ["A=i0 B=i1 Y=o0", "Y=o0 B=i1 A=i0"] {
        let mut d = nand();
        assert_eq!(d.map(&format!(".gate nand2 {pins}")), 1);
        let cell = d.cell(d.outputs()[0]);
        assert_eq!(d.operands(&cell), [d.arg(2), d.arg(1)]);
        assert_eq!(cell.instance(&d.ctx).unwrap(), "u0");
    }
}

#[test]
fn the_graph_ends_at_registers_and_words() {
    // q := !q[1] ++ (q[0] & a), where bit 0 is extracted twice.
    let mut d = Design::new(&[1]);
    let (clock, a, i2) = (d.arg(0), d.arg(1), int_ty(&d.ctx, 2));
    let start = constant(&mut d.ctx, d.body, 2, 0);
    let reg = CompRegOp::new(&mut d.ctx, clock, start, i2);
    d.append(&reg);
    let q = reg.result(&d.ctx);
    let (q0, again, q1) = (d.bit(q, 0), d.bit(q, 0), d.bit(q, 1));
    let and = d.node(&[(q0, false), (a, false)]);
    let and = d.node(&[(and, false), (again, false)]);
    let not = d.node(&[(q1, true)]);
    let next = ConcatOp::new(&mut d.ctx, vec![not, and], i2);
    d.append(&next);
    let next = next.result(&d.ctx);
    let op = reg.get_operation();
    Operation::replace_operand(op, &d.ctx, 1, next);
    d.finish(&[q]);

    let cones = cut(&d.ctx, &d.module).unwrap();
    assert_eq!(cones.aig.inputs.len(), 3, "q[0], a and q[1]");
    assert_eq!(cones.aig.outputs.len(), 2);
    assert!(cones.aig.latches.is_empty());
    cones.aig.check().unwrap();

    let name = |v| {
        let index = cones.leaves.iter().position(|leaf| *leaf == v).unwrap();
        input_name(index)
    };
    let output = |root| {
        let (_, source) = cones.roots.iter().find(|(r, _)| *r == root).unwrap();
        match source {
            Source::Output(index) => output_name(*index),
            other => panic!("{other:?}"),
        }
    };
    let q0 = if cones.leaves.contains(&q0) {
        q0
    } else {
        again
    };
    let gates = format!(
        ".gate nand2 A={} B={} Y=n1\n.gate inv A=n1 Y={}\n.gate inv A={} Y={}",
        name(q0),
        name(a),
        output(and),
        name(q1),
        output(not)
    );
    assert_eq!(d.map(&gates), 3);
    let kept = |op: Ptr<Operation>| Operation::is_op::<CompRegOp>(op, &d.ctx);
    let body = d.body.deref(&d.ctx);
    assert_eq!(body.iter(&d.ctx).filter(|op| kept(*op)).count(), 1);
}

#[test]
fn what_needs_no_cell_gets_none() {
    // A wire, a wire through two inversions, and constants.
    let mut d = Design::new(&[1]);
    let a = d.arg(1);
    let one = constant(&mut d.ctx, d.body, 1, 1);
    let wire = d.node(&[(a, false)]);
    let not = d.node(&[(a, true)]);
    let twice = d.node(&[(not, true)]);
    let zero = d.node(&[(one, true)]);
    let high = d.node(&[(one, false)]);
    let low = d.node(&[(high, true)]);
    d.finish(&[wire, twice, zero, high, low]);
    d.map_without_abc();
    let outputs = d.outputs();
    assert_eq!(outputs[..2], [a, a]);
    let ties = outputs[2..].iter().map(|v| {
        let tie = Operation::get_op::<TieOp>(v.defining_op().unwrap(), &d.ctx).unwrap();
        assert_eq!(tie.cell(&d.ctx), None);
        tie.value(&d.ctx).unwrap()
    });
    assert_eq!(ties.collect::<Vec<_>>(), [false, true, false]);
    assert_eq!(outputs[2], outputs[4], "one tie for each value");
}

#[test]
fn a_module_without_logic_stays_as_it_is() {
    let mut d = Design::new(&[4]);
    let a = d.arg(1);
    d.finish(&[a]);
    let before = d.module.disp(&d.ctx).to_string();
    d.map_without_abc();
    assert_eq!(d.module.disp(&d.ctx).to_string(), before);
}

#[test]
fn constants_from_abc_become_ties() {
    // a & !a, which only ABC finds to be constant.
    let mut d = Design::new(&[1]);
    let a = d.arg(1);
    let y = d.node(&[(a, false), (a, true)]);
    let z = d.node(&[(y, true)]);
    d.finish(&[y, z]);
    let cones = cut(&d.ctx, &d.module).unwrap();
    assert_eq!(cones.aig.outputs[0].lit, AigLit::new(2).unwrap());
    let gates = ".gate _const0_ z=o0\n.gate _const1_ z=o1";
    assert_eq!(d.map(gates), 0);
    let value = |v: Value| {
        let tie = Operation::get_op::<TieOp>(v.defining_op().unwrap(), &d.ctx);
        tie.unwrap().value(&d.ctx).unwrap()
    };
    let outputs = d.outputs();
    assert_eq!((value(outputs[0]), value(outputs[1])), (false, true));
}

#[test]
fn an_output_pin_may_be_open() {
    // A half adder, of which only one output is used.
    for (gate, used) in [("A=i0 B=i1 C=o0", 0), ("A=i0 B=i1 S=o0", 1)] {
        let mut d = nand();
        assert_eq!(d.map(&format!(".gate ha {gate}")), 1);
        let y = d.outputs()[0];
        assert_eq!(d.cell_name(y), "ha");
        assert_eq!(d.cell(y).results(&d.ctx)[used], y);
    }
}

#[test]
fn new_instances_do_not_take_a_used_name() {
    let mut d = nand();
    let mut names = InstanceNames::new(&d.ctx, &d.module);
    names.taken.insert("u1".into());
    assert_eq!([names.next(), names.next()], ["u0", "u2"]);

    let (child, _) = module(&mut d.ctx, "child", vec![]);
    let child = child.get_symbol_name(&d.ctx);
    let out = d.body.deref(&d.ctx).get_tail().unwrap();
    let instance = InstanceOp::new(
        &mut d.ctx,
        "u0".to_string().into(),
        IdentifierAttr::new(child),
        vec![],
        vec![],
    );
    instance.get_operation().insert_before(&d.ctx, out);
    d.map(".gate nand2 A=i0 B=i1 Y=o0");
    assert_eq!(d.cell(d.outputs()[0]).instance(&d.ctx).unwrap(), "u1");
}

#[test]
fn a_wrong_answer_changes_nothing() {
    for (gates, reason) in [
        ("", "nothing drives output o0"),
        (".gate nor2 A=i0 B=i1 Y=o0", "does not have"),
        (".gate bad A=i0 Y=o0", "says not to use"),
        (".gate dff C=i0 D=i1 Q=o0", "not combinational or buffer"),
        (".gate nand2 A=i0 Y=o0", "input B of a nand2 has no net"),
        (".gate nand2 A=i0 B=i1 Z=o0", "has no pin Z"),
        (
            ".gate nand2 A=i0 A=i0 B=i1 Y=o0",
            "pin A of a nand2 has two nets",
        ),
        (".gate inv A=n1 Y=o0\n.gate inv A=i0 Y=n1", "net n1 before"),
        (".gate inv A=i7 Y=o0", "net i7 before"),
        (
            ".gate inv A=i0 Y=o0\n.gate inv A=i1 Y=o0",
            "o0 has two drivers",
        ),
        (".gate inv A=i0 Y=i1", "i1 has two drivers"),
        (".gate _const0_", "wrong pin"),
        (".names i0 o0\n1 1", "line 2: '.names' is not expected"),
        (".gate inv A Y=o0", "line 2: expected pin=net"),
        (".gate", "line 2: a .gate without a cell"),
    ] {
        let mut d = nand();
        let before = d.module.disp(&d.ctx).to_string();
        let text = format!(".model m\n{gates}\n.end\n");
        let result = map_with(&mut d.ctx, &d.module, &d.library, |_| Ok(text));
        let error = result.unwrap_err().disp(&d.ctx).to_string();
        assert!(error.contains(reason), "expected '{reason}' in: {error}");
        assert_eq!(d.module.disp(&d.ctx).to_string(), before);
    }
}

#[test]
fn lines_of_a_blif_file() {
    let text =
        "# comment\n.model m\n.inputs a \\\n b\n\n.gate x A=a \\\n B=b Y=y # end\n.end\nrest";
    let gates = read_gates(text).unwrap();
    let pins = vec![("A", "a"), ("B", "b"), ("Y", "y")];
    assert_eq!(gates, [Gate { cell: "x", pins }]);
    // A file that was cut off.
    for text in ["", ".model m\n.gate x A=a", ".gate x \\"] {
        assert!(read_gates(text).unwrap_err().what.contains("ends"));
    }
}

#[test]
fn abc_that_does_not_work_is_an_error() {
    let dir = std::env::temp_dir();
    let missing = dir.join("pliron-circt-no-such-file");
    let own = std::path::PathBuf::from(file!());
    for (program, liberty, reason) in [
        ("sh".into(), missing.clone(), "cannot read"),
        (missing, own.clone(), "cannot run"),
        // This runs, but writes no result.
        ("true".into(), own, "ABC wrote no netlist"),
    ] {
        let mut d = nand();
        let abc = Abc { program, liberty };
        let result = map_with_abc(&mut d.ctx, &d.module, &d.library, &abc);
        let error = result.unwrap_err().disp(&d.ctx).to_string();
        assert!(error.contains(reason), "expected '{reason}' in: {error}");
    }
}
