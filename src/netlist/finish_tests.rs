//! Tests of the last steps to a fully mapped netlist: ties and buffers.

// The numbers are small, so the arithmetic on them cannot overflow.
#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use pliron::{
    basic_block::BasicBlock,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    printable::Printable,
    r#type::{TypeHandle, Typed},
    value::Value,
};

use super::*;
use crate::{
    comb::{ConcatOp, ExtractOp},
    hw::{ConstantOp, ModuleOp, OutputOp},
    seq::{ClockType, CompRegOp, FromResetOp, ResetType, ToResetOp},
    synth::builder::index_attr,
    test_support::{arg, constant, context, int_ty, module},
};

const LIBERTY: &str = r#"library (l) {
  cell (inv) { area : 1; pin (A) { direction : input; }
    pin (Y) { direction : output; function : "!A"; } }
  cell (and2) { area : 1; pin (A) { direction : input; } pin (B) { direction : input; }
    pin (Y) { direction : output; function : "A & B"; } }
  cell (buf) { area : 2; pin (A) { direction : input; }
    pin (X) { direction : output; function : "A"; } }
  cell (tie_big) { area : 9;
    pin (HI) { direction : output; function : "1"; }
    pin (LO) { direction : output; function : "0"; } }
  cell (tie_one) { area : 2; pin (HI) { direction : output; function : "1"; } }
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
    /// A module with a clock, a reset and inputs of these widths.
    fn new(widths: &[u32]) -> Self {
        let mut ctx = context();
        let name = "cells".try_into().unwrap();
        let library = read_liberty(&mut ctx, name, LIBERTY).unwrap().library;
        let mut types: Vec<TypeHandle> =
            vec![ClockType::get(&ctx).into(), ResetType::get(&ctx).into()];
        types.extend(widths.iter().map(|w| int_ty(&ctx, *w)));
        let (module, body) = module(&mut ctx, "top", types);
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

    fn append(&self, op: &impl Op) {
        op.get_operation().insert_at_back(self.body, &self.ctx);
    }

    fn cell(&mut self, kind: &str, name: &str, nets: &[Value]) -> Value {
        let def = self.library.cell(&self.ctx, kind).unwrap();
        let nets = nets.to_vec();
        let cell = CellOp::new(&mut self.ctx, &self.library, &def, name, nets).unwrap();
        self.append(&cell);
        cell.results(&self.ctx)[0]
    }

    fn finish(&mut self, outputs: &[Value]) {
        let out = OutputOp::new(&mut self.ctx, outputs.to_vec());
        self.append(&out);
        self.module.declare_numbered_outputs(&self.ctx).unwrap();
    }

    fn check(&self) {
        let libraries = [self.library];
        check_netlist(&self.ctx, &self.module, &libraries, NetlistForm::Mapped).unwrap();
    }

    fn ties(&mut self) -> usize {
        let count = map_ties(&mut self.ctx, &self.module, &self.library).unwrap();
        self.check();
        count
    }

    fn buffer(&mut self, max: usize) -> usize {
        let count = buffer_fanout(&mut self.ctx, &self.module, &self.library, "buf", max).unwrap();
        self.check();
        count
    }

    fn all<T: Op>(&self) -> Vec<T> {
        let body = self.body.deref(&self.ctx);
        let ops = body.iter(&self.ctx);
        ops.filter_map(|op| Operation::get_op::<T>(op, &self.ctx))
            .collect()
    }

    fn operands(&self, op: Ptr<Operation>) -> Vec<Value> {
        op.deref(&self.ctx).operands().collect()
    }

    /// The net that drives `v` in the end, and the number of buffers between.
    fn trace(&self, mut v: Value) -> (Value, usize) {
        let mut depth = 0;
        while let Some(op) = v.defining_op() {
            let buffer = Operation::get_op::<CellOp>(op, &self.ctx).is_some_and(|c| {
                let name: String = c.cell(&self.ctx).unwrap().cell.into();
                name == "buf"
            });
            let alias = Operation::is_op::<FromResetOp>(op, &self.ctx)
                || Operation::is_op::<ToResetOp>(op, &self.ctx);
            if !buffer && !alias {
                break;
            }
            depth += usize::from(buffer);
            v = op.deref(&self.ctx).get_operand(0);
        }
        (v, depth)
    }

    /// The most readers of any net but clocks, counted without the pass.
    fn worst_fanout(&self) -> usize {
        let clock: TypeHandle = ClockType::get(&self.ctx).into();
        let mut readers: HashMap<Value, usize> = HashMap::new();
        for op in self.body.deref(&self.ctx).iter(&self.ctx) {
            let alias = Operation::is_op::<FromResetOp>(op, &self.ctx)
                || Operation::is_op::<ToResetOp>(op, &self.ctx);
            if alias || Operation::is_op::<ExtractOp>(op, &self.ctx) {
                continue;
            }
            for mut v in self.operands(op) {
                while let Some(def) = v.defining_op().filter(|def| {
                    Operation::is_op::<FromResetOp>(*def, &self.ctx)
                        || Operation::is_op::<ToResetOp>(*def, &self.ctx)
                }) {
                    v = def.deref(&self.ctx).get_operand(0);
                }
                if v.get_type(&self.ctx) != clock {
                    *readers.entry(v).or_default() += 1;
                }
            }
        }
        readers.into_values().max().unwrap_or(0)
    }
}

#[test]
fn constants_become_tie_cells() {
    // An output word, an output bit, and an unused constant.
    let mut d = Design::new(&[]);
    let word = constant(&mut d.ctx, d.body, 3, 0b110);
    let bit = constant(&mut d.ctx, d.body, 1, 1);
    constant(&mut d.ctx, d.body, 8, 7);
    d.finish(&[word, bit]);
    assert_eq!(d.ties(), 2, "one for each value");
    assert!(d.all::<ConstantOp>().is_empty());
    let out = d.operands(d.all::<OutputOp>()[0].get_operation());
    let bits = d.operands(out[0].defining_op().unwrap());
    assert_eq!((bits[0], bits[1]), (out[1], out[1]));
    let tie = |v: Value| {
        let tie = Operation::get_op::<TieOp>(v.defining_op().unwrap(), &d.ctx).unwrap();
        let cell: String = tie.cell(&d.ctx).unwrap().cell.into();
        let name = tie.instance(&d.ctx).unwrap();
        (tie.value(&d.ctx).unwrap(), cell, name)
    };
    // The small cell has no output that is 0.
    assert_eq!(tie(out[1]), (true, "tie_one".into(), "tie_high".into()));
    assert_eq!(tie(bits[2]), (false, "tie_big".into(), "tie_low".into()));
}

#[test]
fn a_constant_inside_a_word_is_tied() {
    let mut d = Design::new(&[1]);
    let two = constant(&mut d.ctx, d.body, 2, 0b10);
    let (a, i3) = (d.arg(2), int_ty(&d.ctx, 3));
    let word = ConcatOp::new(&mut d.ctx, vec![two, a], i3);
    d.append(&word);
    let word = word.result(&d.ctx);
    d.finish(&[word]);
    assert_eq!(d.ties(), 2);
    let out = d.operands(d.all::<OutputOp>()[0].get_operation())[0];
    let bits = d.operands(out.defining_op().unwrap());
    assert_eq!(bits.len(), 3, "a word is not made of words");
    assert_eq!(bits[2], a);
}

#[test]
fn ties_keep_their_cells_and_unused_ones_go() {
    let mut d = Design::new(&[]);
    let own = TieOp::new(&mut d.ctx, true);
    let cell = CellRefAttr {
        library: "cells".try_into().unwrap(),
        cell: "tie_big".try_into().unwrap(),
    };
    own.map(&d.ctx, cell.clone(), "tie_high");
    d.append(&own);
    let (new, unused) = (TieOp::new(&mut d.ctx, true), TieOp::new(&mut d.ctx, false));
    d.append(&new);
    d.append(&unused);
    let nets = [own.result(&d.ctx), new.result(&d.ctx)];
    d.finish(&nets);
    assert_eq!(d.ties(), 1);
    assert_eq!(d.all::<TieOp>().len(), 2);
    assert_eq!(own.cell(&d.ctx), Some(cell));
    assert_eq!(new.instance(&d.ctx).unwrap(), "tie_high_1");
    assert_eq!(d.ties(), 0, "a second run changes nothing");
}

#[test]
fn what_cannot_be_tied_is_an_error() {
    let error = |d: &mut Design| {
        let before = d.module.disp(&d.ctx).to_string();
        let result = map_ties(&mut d.ctx, &d.module, &d.library);
        assert_eq!(d.module.disp(&d.ctx).to_string(), before);
        result.unwrap_err().disp(&d.ctx).to_string()
    };
    let mut d = Design::new(&[]);
    let zero = constant(&mut d.ctx, d.body, 1, 0);
    d.finish(&[zero]);
    d.library.mark_dont_use(&d.ctx, "tie_big").unwrap();
    assert!(error(&mut d).contains("no tie cell for the constant 0"));

    let mut d = Design::new(&[1]);
    let (clock, a, i1) = (d.arg(0), d.arg(2), int_ty(&d.ctx, 1));
    let reg = CompRegOp::new(&mut d.ctx, clock, a, i1);
    d.append(&reg);
    let q = reg.result(&d.ctx);
    d.finish(&[q]);
    assert!(error(&mut d).contains("seq.compreg must be mapped before"));
}

#[test]
fn a_net_gets_buffers_only_above_the_limit() {
    for (readers, max, buffers) in [
        (4, 4, 0),
        (5, 4, 2),
        (16, 4, 4),
        // 5 buffers for the readers, and 2 for those.
        (17, 4, 7),
        (9, 2, 5 + 3 + 2),
        (40, 16, 3),
    ] {
        let mut d = Design::new(&[1]);
        let a = d.arg(2);
        for i in 0..readers {
            d.cell("inv", &format!("i{i}"), &[a]);
        }
        d.finish(&[]);
        assert_eq!(d.buffer(max), buffers, "{readers} readers, at most {max}");
        assert!(d.worst_fanout() <= max);
        let mut depths = Vec::new();
        for cell in d.all::<CellOp>() {
            if !cell.instance(&d.ctx).unwrap().contains("buf") {
                let (source, depth) = d.trace(d.operands(cell.get_operation())[0]);
                assert_eq!(source, a);
                depths.push(depth);
            }
        }
        assert_eq!(depths.len(), readers);
        depths.dedup();
        assert_eq!(depths.len(), 1, "every reader is equally deep");
        assert_eq!(d.buffer(max), 0, "a second run changes nothing");
    }
}

#[test]
fn every_kind_of_reader_counts() {
    // Both pins of a cell, two outputs, a bit of a word, and a bit of a port that
    // is extracted twice.
    let mut d = Design::new(&[2]);
    let word = d.arg(2);
    let (i1, i2) = (int_ty(&d.ctx, 1), int_ty(&d.ctx, 2));
    let mut bit = || {
        let low = index_attr(&d.ctx, 1);
        let bit = ExtractOp::new(&mut d.ctx, word, low, i1);
        d.append(&bit);
        bit.result(&d.ctx)
    };
    let (a, b) = (bit(), bit());
    let y = d.cell("and2", "u0", &[a, b]);
    let concat = ConcatOp::new(&mut d.ctx, vec![a, y], i2);
    d.append(&concat);
    let concat = concat.result(&d.ctx);
    d.finish(&[a, b, concat]);
    assert_eq!(d.worst_fanout(), 3, "the two extracts look like two nets");
    assert_eq!(d.buffer(4), 2);
    assert_eq!(d.all::<ExtractOp>().len(), 1);
    assert!(d.worst_fanout() <= 4);
}

#[test]
fn a_reset_is_buffered_with_its_other_type_and_a_clock_is_not() {
    let mut d = Design::new(&[1]);
    let (clock, reset, a) = (d.arg(0), d.arg(1), d.arg(2));
    let level = FromResetOp::new(&mut d.ctx, reset);
    d.append(&level);
    let level = level.result(&d.ctx);
    let mut outputs = Vec::new();
    for i in 0..5 {
        // The pins are C, D and R in the order of the file.
        outputs.push(d.cell("dffr", &format!("r{i}"), &[clock, a, reset]));
        outputs.push(d.cell("inv", &format!("i{i}"), &[level]));
    }
    d.finish(&outputs);
    assert_eq!(d.worst_fanout(), 10);
    // Three for the 10 readers of the reset, and two for the 5 of the input.
    assert_eq!(d.buffer(4), 5);
    assert!(d.worst_fanout() <= 4);
    for cell in d.all::<CellOp>() {
        let nets = d.operands(cell.get_operation());
        let name = cell.instance(&d.ctx).unwrap();
        if name.starts_with('r') {
            assert_eq!(nets[0], clock);
            assert_eq!(d.trace(nets[1]), (a, 1));
            assert_eq!(d.trace(nets[2]), (reset, 1));
        } else if name.starts_with('i') && !name.contains("buf") {
            assert_eq!(d.trace(nets[0]), (reset, 1));
        }
    }
}

#[test]
fn only_a_data_buffer_and_a_possible_limit_are_accepted() {
    let mut d = Design::new(&[]);
    d.finish(&[]);
    for (cell, max, reason) in [
        ("buf", 1, "at least 2"),
        ("buf", 0, "at least 2"),
        ("inv", 4, "not a data buffer"),
        ("bug", 4, "has no cell 'bug'"),
    ] {
        let result = buffer_fanout(&mut d.ctx, &d.module, &d.library, cell, max);
        let error = result.unwrap_err().disp(&d.ctx).to_string();
        assert!(error.contains(reason), "expected '{reason}' in: {error}");
    }
}
