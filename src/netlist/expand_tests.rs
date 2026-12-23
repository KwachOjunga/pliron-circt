//! Tests of the expansion of cells. That a mapped design is equal to its source
//! after it is checked by `tools/irsim/tests/map.rs`.

use pliron::{
    basic_block::BasicBlock,
    common_traits::Named,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    op::{Op, verify_op},
    operation::Operation,
    printable::Printable,
    r#type::TypeHandle,
    value::Value,
};

use super::*;
use crate::{
    comb::eval::get_constant_value,
    hw::{ModuleOp, OutputOp},
    seq::{ClockType, CompRegOp, FirRegOp, ResetType},
    synth::{AndInvOp, Form, check_form},
    test_support::{arg, context, int_ty, module},
};

const LIBERTY: &str = r#"library (l) {
  cell (half) { area : 1; pin (A) { direction : input; } pin (B) { direction : input; }
    pin (CO) { direction : output; function : "A & B"; }
    pin (NB) { direction : output; function : "!B"; } }
  cell (tie) { area : 1; pin (HI) { direction : output; function : "1"; } }
  cell (both) { area : 1; ff (IQ, IQN) { clocked_on : "C"; next_state : "D"; }
    pin (D) { direction : input; } pin (C) { direction : input; clock : true; }
    pin (Q) { direction : output; function : "IQ"; }
    pin (QN) { direction : output; function : "IQN"; } }
  cell (enable) { area : 1;
    ff (IQ, IQN) { clocked_on : "C"; next_state : "(D & E) | (IQ & !E)"; preset : "S"; }
    pin (C) { direction : input; clock : true; } pin (D) { direction : input; }
    pin (E) { direction : input; } pin (S) { direction : input; }
    pin (Q) { direction : output; function : "IQ"; } }
  cell (falling) { area : 1; ff (IQ, IQN) { clocked_on : "!C"; next_state : "D"; }
    pin (C) { direction : input; clock : true; } pin (D) { direction : input; }
    pin (Q) { direction : output; function : "IQ"; } }
  cell (set_clear) { area : 1;
    ff (IQ, IQN) { clocked_on : "C"; next_state : "D"; preset : "S"; clear : "R";
      clear_preset_var1 : L; clear_preset_var2 : L; }
    pin (C) { direction : input; clock : true; } pin (D) { direction : input; }
    pin (R) { direction : input; } pin (S) { direction : input; }
    pin (Q) { direction : output; function : "IQ"; } }
  cell (latch) { area : 1; latch (IQ, IQN) { enable : "G"; data_in : "D"; }
    pin (G) { direction : input; clock : true; } pin (D) { direction : input; }
    pin (Q) { direction : output; function : "IQ"; } }
}"#;

struct Design {
    ctx: Context,
    library: LibraryOp,
    module: ModuleOp,
    body: Ptr<BasicBlock>,
}

impl Design {
    /// A module with a clock, two resets and two bits.
    fn new() -> Self {
        let mut ctx = context();
        let name = "cells".try_into().unwrap();
        let library = read_liberty(&mut ctx, name, LIBERTY).unwrap().library;
        let reset: TypeHandle = ResetType::get(&ctx).into();
        let i1 = int_ty(&ctx, 1);
        let types = vec![ClockType::get(&ctx).into(), reset, reset, i1, i1];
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

    /// An instance of `kind` with these arguments of the module on its pins.
    fn cell(&mut self, kind: &str, name: &str, args: &[usize]) -> Vec<Value> {
        let def = self.library.cell(&self.ctx, kind).unwrap();
        let nets = args.iter().map(|i| self.arg(*i)).collect();
        let cell = CellOp::new(&mut self.ctx, &self.library, &def, name, nets).unwrap();
        cell.get_operation().insert_at_back(self.body, &self.ctx);
        cell.results(&self.ctx)
    }

    fn finish(&mut self, outputs: Vec<Value>) {
        let out = OutputOp::new(&mut self.ctx, outputs);
        out.get_operation().insert_at_back(self.body, &self.ctx);
        self.module.declare_numbered_outputs(&self.ctx).unwrap();
    }

    fn expand(&mut self) -> usize {
        let count = expand_cells(&mut self.ctx, &self.module, &[self.library]).unwrap();
        verify_op(&self.module, &self.ctx).unwrap();
        check_form(&self.ctx, &self.module, Form::BitBlasted).unwrap();
        count
    }

    /// What drives the outputs.
    fn outputs(&self) -> Vec<Value> {
        let end = self.body.deref(&self.ctx).get_terminator(&self.ctx);
        end.unwrap().deref(&self.ctx).operands().collect()
    }

    fn get<T: Op>(&self, v: Value) -> T {
        Operation::get_op::<T>(v.defining_op().unwrap(), &self.ctx).unwrap()
    }
}

#[test]
fn logic_and_ties_become_their_functions() {
    let mut d = Design::new();
    let mut nets = d.cell("half", "u0", &[3, 4]);
    let tie = TieOp::new(&mut d.ctx, true);
    tie.get_operation().insert_at_back(d.body, &d.ctx);
    nets.push(tie.result(&d.ctx));
    d.finish(nets);
    assert_eq!(d.expand(), 2);
    let outputs = d.outputs();
    let and = d.get::<AndInvOp>(outputs[0]).literals(&d.ctx).unwrap();
    assert_eq!(and, [(d.arg(3), false), (d.arg(4), false)]);
    let not = d.get::<AndInvOp>(outputs[1]).literals(&d.ctx).unwrap();
    assert_eq!(not, [(d.arg(4), true)]);
    assert!(!get_constant_value(&d.ctx, outputs[2]).unwrap().is_zero());
    assert_eq!(d.expand(), 0);
}

#[test]
fn a_flop_becomes_a_register_with_both_outputs() {
    let mut d = Design::new();
    // The pins are D and C.
    let nets = d.cell("both", "r0", &[3, 0]);
    nets[0].set_name(&d.ctx, Some("count_0".try_into().unwrap()));
    d.finish(nets);
    assert_eq!(d.expand(), 1);
    let outputs = d.outputs();
    let register = d.get::<CompRegOp>(outputs[0]).get_operation();
    let nets: Vec<Value> = register.deref(&d.ctx).operands().collect();
    assert_eq!(nets, [d.arg(0), d.arg(3)]);
    assert_eq!(outputs[0].given_name(&d.ctx).unwrap().as_ref(), "count_0");
    let not = d.get::<AndInvOp>(outputs[1]).literals(&d.ctx).unwrap();
    assert_eq!(not, [(outputs[0], true)]);
    // No placeholder is left.
    assert_eq!(d.body.deref(&d.ctx).iter(&d.ctx).count(), 3);
}

#[test]
fn a_next_state_may_use_the_state_and_a_preset_is_a_reset() {
    let mut d = Design::new();
    // C, D, E and S. The first of the two resets is not used.
    let nets = d.cell("enable", "r0", &[0, 3, 4, 2]);
    d.finish(nets);
    d.expand();
    let state = d.outputs()[0];
    let register = d.get::<FirRegOp>(state);
    assert_eq!(register.reset(&d.ctx), d.arg(2));
    assert!(register.is_async_reset(&d.ctx).unwrap());
    let value = get_constant_value(&d.ctx, register.reset_value(&d.ctx)).unwrap();
    assert!(!value.is_zero());
    let text = d.module.disp(&d.ctx).to_string();
    assert!(text.contains("active_high"), "{text}");

    // The next state depends on D, E and the state.
    let next = register.get_operation().deref(&d.ctx).get_operand(1);
    let mut leaves = std::collections::HashSet::new();
    let mut pending = vec![next];
    while let Some(v) = pending.pop() {
        let node = v.defining_op();
        match node.and_then(|op| Operation::get_op::<AndInvOp>(op, &d.ctx)) {
            Some(node) => pending.extend(node.literals(&d.ctx).unwrap().iter().map(|l| l.0)),
            None => {
                leaves.insert(v);
            }
        }
    }
    assert_eq!(leaves, [d.arg(3), d.arg(4), state].into());
}

#[test]
fn what_cannot_be_expanded_is_an_error() {
    for (kind, args, reason) in [
        ("falling", &[0, 3][..], "it uses the falling edge"),
        ("set_clear", &[0, 3, 1, 2], "both a clear and a preset"),
        ("latch", &[0, 3], "its function is not known"),
    ] {
        let mut d = Design::new();
        let mut nets = d.cell("half", "u0", &[3, 4]);
        nets.extend(d.cell(kind, "u1", args));
        d.finish(nets);
        let before = d.module.disp(&d.ctx).to_string();
        let result = expand_cells(&mut d.ctx, &d.module, &[d.library]);
        let error = result.unwrap_err().disp(&d.ctx).to_string();
        assert!(error.contains(reason), "expected '{reason}' in: {error}");
        assert_eq!(d.module.disp(&d.ctx).to_string(), before);
    }
}
