//! The cycle simulator.
//!
//! [`Sim::new`] elaborates a set of `hw.module`s from a top module: every SSA
//! value of every module instance becomes one *slot*, and `hw.wire`,
//! `hw.instance` and port connections become aliases. What is left is a
//! transition system over the slots, which no longer needs the `Context`:
//!
//! ```text
//! settle:  combinational slots := F(state, inputs)
//! tick:    state := next(state, inputs), sampled just before the edge
//! ```
//!
//! # Semantics
//!
//! - Every state element ticked by one [`Sim::tick`] samples the settled
//!   values before the edge, so no update sees another one.
//! - An asynchronous reset acts whenever the design settles, not only at an
//!   edge. The state keeps the reset value after the reset is released.
//! - `seq.clock_gate` samples its enable before the edge.
//! - Memories follow `read_during_write`. With `undefined`, a read of a word
//!   written on the same edge is unspecified. An out-of-bounds write does
//!   nothing and an out-of-bounds read is unspecified.
//! - Two writes to one word on one edge follow `write_conflict`: with
//!   `last-wins`, the later op in the block is stored. With `undefined`, bits
//!   on which they differ are unspecified.
//! - Registers and memories start unspecified (as 0).
//!
//! Unspecified values are tracked by [`Word`].
//!
//! # Limits
//!
//! Values are integers, clocks and resets. Aggregate types, `sv` ops,
//! external modules and derived clocks other than `seq.clock_gate` are
//! rejected by [`Sim::new`].

use crate::word::Word;
use pliron::{
    builtin::{attributes::BoolAttr, op_interfaces::SymbolOpInterface, types::IntegerType},
    context::{Context, Ptr},
    identifier::Identifier,
    linked_list::ContainsLinkedList,
    op::Op,
    operation::Operation,
    r#type::{TypeHandle, Typed},
    utils::apint::APInt,
    value::Value,
};
use pliron_circt::{
    comb::{CombFn, EvalError},
    hw::{ConstantOp, InstanceOp, ModuleOp, OutputOp, WireOp, validation::validate_modules},
    seq::{
        ClockGateOp, ClockType, CompRegOp, FirRegOp, FromResetOp, HLMemOp, HLMemReadOp,
        HLMemWriteOp, MemoryType, ResetType, ToResetOp,
    },
    synth::AndInvOp,
};
use std::collections::{HashMap, HashSet};
use std::num::NonZero;

#[derive(Debug, thiserror::Error)]
pub enum SimError {
    #[error("the design does not validate: {0}")]
    Invalid(String),
    #[error("no module named '{0}'")]
    NoModule(String),
    #[error("{0} cannot be simulated")]
    Unsupported(String),
    #[error("combinational cycle through '{0}'")]
    CombCycle(String),
    #[error("no {0} named '{1}'")]
    NoSuchName(&'static str, String),
    #[error("'{port}' has {want} bits, but the value has {got}")]
    Width {
        port: String,
        want: usize,
        got: usize,
    },
    #[error("the design has {0} clocks; name the one to tick")]
    ClockCount(usize),
    #[error(transparent)]
    Eval(#[from] EvalError),
}

type Slot = usize;

/// What drives a slot.
#[derive(Clone, Debug)]
enum Def {
    /// Not driven by anything the simulator runs (a memory handle, or an
    /// op result not visited yet).
    None,
    Input,
    Const,
    Alias(Slot),
    Comb(CombFn, Vec<Slot>),
    /// `synth.and_inv`: operands and whether each is inverted.
    AndInv(Vec<(Slot, bool)>),
    /// A register; the index is into `Sim::regs`.
    Reg(usize),
    /// A memory read port.
    ReadPort,
    ClockGate {
        clock: Slot,
        enable: Slot,
    },
}

#[derive(Clone, Debug)]
struct Reset {
    slot: Slot,
    value: Slot,
    is_async: bool,
    active_low: bool,
}

/// A clock as a state element sees it: a top-level clock port, seen through
/// clock gates.
#[derive(Clone, Debug)]
struct Clock {
    port: Slot,
    enables: Vec<Slot>,
}

#[derive(Clone, Debug)]
struct Reg {
    out: Slot,
    clock: Clock,
    next: Slot,
    reset: Option<Reset>,
    state: Word,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadDuringWrite {
    ReadFirst,
    WriteFirst,
    Undefined,
}

#[derive(Clone, Debug)]
struct WritePort {
    clock: Clock,
    addr: Slot,
    data: Slot,
    enable: Slot,
}

#[derive(Clone, Debug)]
struct ReadPort {
    clock: Clock,
    addr: Slot,
    out: Slot,
}

#[derive(Clone, Debug)]
struct Memory {
    width: usize,
    policy: ReadDuringWrite,
    /// Whether the last of several writes to one word is stored. Otherwise
    /// bits on which they differ are unspecified.
    last_wins: bool,
    words: Vec<Word>,
    writes: Vec<WritePort>,
    reads: Vec<ReadPort>,
}

/// A combinational evaluation step.
#[derive(Clone, Debug)]
enum Step {
    Comb(Slot, CombFn, Vec<Slot>),
    AndInv(Slot, Vec<(Slot, bool)>),
    /// The output of a register with an asynchronous reset.
    AsyncReg(usize),
}

/// Whether an edge reaches a state element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Yes,
    No,
    /// It depends on an unspecified value.
    Maybe,
}

#[derive(Clone, Debug)]
struct Port {
    name: String,
    slot: Slot,
    is_clock: bool,
}

/// A simulation of one design. It owns everything it needs: the IR can be
/// changed or dropped after [`Sim::new`].
#[derive(Clone, Debug)]
pub struct Sim {
    values: Vec<Word>,
    changed: Vec<bool>,
    dirty: bool,
    steps: Vec<Step>,
    regs: Vec<Reg>,
    mems: Vec<Memory>,
    inputs: Vec<Port>,
    outputs: Vec<Port>,
    wires: HashMap<String, Slot>,
}

impl Sim {
    /// Elaborate the module named `top` and everything it instantiates.
    /// `modules` must contain every instantiated module.
    pub fn new(ctx: &Context, modules: &[ModuleOp], top: &str) -> Result<Self, SimError> {
        // The rest relies on each op's local contract, on instances matching
        // their callees and on the hierarchy not being recursive.
        validate_modules(ctx, modules).map_err(|e| SimError::Invalid(e.to_string()))?;
        let by_name: HashMap<String, ModuleOp> = modules
            .iter()
            .map(|m| (m.get_symbol_name(ctx).to_string(), *m))
            .collect();
        Elaborator {
            ctx,
            modules: by_name,
            defs: Vec::new(),
            values: Vec::new(),
            names: Vec::new(),
            regs: Vec::new(),
            mems: Vec::new(),
            wires: HashMap::new(),
        }
        .run(top)
    }

    /// Names of the data and reset inputs, in port order.
    pub fn inputs(&self) -> impl Iterator<Item = &str> {
        self.inputs
            .iter()
            .filter(|p| !p.is_clock)
            .map(|p| p.name.as_str())
    }

    /// Names of the clock inputs, in port order.
    pub fn clocks(&self) -> impl Iterator<Item = &str> {
        self.inputs
            .iter()
            .filter(|p| p.is_clock)
            .map(|p| p.name.as_str())
    }

    /// Names of the outputs, in port order.
    pub fn outputs(&self) -> impl Iterator<Item = &str> {
        self.outputs.iter().map(|p| p.name.as_str())
    }

    /// The width of a data or reset input.
    pub fn input_width(&self, port: &str) -> Result<usize, SimError> {
        Ok(self.values[self.input_slot(port)?].width())
    }

    fn input_slot(&self, port: &str) -> Result<Slot, SimError> {
        self.inputs
            .iter()
            .find(|p| p.name == port && !p.is_clock)
            .map(|p| p.slot)
            .ok_or_else(|| SimError::NoSuchName("input", port.to_string()))
    }

    /// Drive an input. Clocks are not driven: see [`Sim::tick`].
    pub fn set(&mut self, port: &str, value: Word) -> Result<(), SimError> {
        let slot = self.input_slot(port)?;
        let want = self.values[slot].width();
        if value.width() != want {
            return Err(SimError::Width {
                port: port.to_string(),
                want,
                got: value.width(),
            });
        }
        self.write(slot, value);
        Ok(())
    }

    /// Drive an input with the low bits of `value`.
    pub fn set_u64(&mut self, port: &str, value: u64) -> Result<(), SimError> {
        let w = nz(self.input_width(port)?);
        self.set(port, Word::known(APInt::from_u64(value, w)))
    }

    /// The settled value of an output.
    pub fn get(&mut self, port: &str) -> Result<Word, SimError> {
        let slot = self
            .outputs
            .iter()
            .find(|p| p.name == port)
            .map(|p| p.slot)
            .ok_or_else(|| SimError::NoSuchName("output", port.to_string()))?;
        self.settle()?;
        Ok(self.values[slot].clone())
    }

    /// The settled value of an `hw.wire`, by its name with the instance path
    /// in front (`u_rx.state`).
    pub fn wire(&mut self, name: &str) -> Result<Word, SimError> {
        let slot = *self
            .wires
            .get(name)
            .ok_or_else(|| SimError::NoSuchName("wire", name.to_string()))?;
        self.settle()?;
        Ok(self.values[slot].clone())
    }

    /// One active edge of the design's only clock.
    pub fn tick(&mut self) -> Result<(), SimError> {
        let clocks: Vec<Slot> = self
            .inputs
            .iter()
            .filter(|p| p.is_clock)
            .map(|p| p.slot)
            .collect();
        match clocks[..] {
            [clock] => self.edge(clock),
            _ => Err(SimError::ClockCount(clocks.len())),
        }
    }

    /// One active edge of the clock input `clock`. State on other clocks
    /// keeps its value.
    pub fn tick_clock(&mut self, clock: &str) -> Result<(), SimError> {
        let slot = self
            .inputs
            .iter()
            .find(|p| p.name == clock && p.is_clock)
            .map(|p| p.slot)
            .ok_or_else(|| SimError::NoSuchName("clock", clock.to_string()))?;
        self.edge(slot)
    }

    fn write(&mut self, slot: Slot, value: Word) {
        if self.values[slot] != value {
            self.values[slot] = value;
            self.changed[slot] = true;
            self.dirty = true;
        }
    }

    /// Bring every combinational slot up to date.
    fn settle(&mut self) -> Result<(), SimError> {
        if !self.dirty {
            return Ok(());
        }
        // Steps are in dependency order, so one pass is enough. A step whose
        // inputs did not change is skipped.
        for i in 0..self.steps.len() {
            let (slot, value) = match &self.steps[i] {
                Step::Comb(slot, f, args) => {
                    if !args.iter().any(|a| self.changed[*a]) {
                        continue;
                    }
                    let args: Vec<&Word> = args.iter().map(|a| &self.values[*a]).collect();
                    (*slot, Word::apply(*f, &args)?)
                }
                Step::AndInv(slot, literals) => {
                    if !literals.iter().any(|(a, _)| self.changed[*a]) {
                        continue;
                    }
                    let literals: Vec<(&Word, bool)> = literals
                        .iter()
                        .map(|(a, inv)| (&self.values[*a], *inv))
                        .collect();
                    (*slot, Word::and_inv(&literals)?)
                }
                Step::AsyncReg(r) => {
                    let reg = &self.regs[*r];
                    let value = reg.after_reset(&self.values, &reg.state);
                    let out = reg.out;
                    self.regs[*r].state = value.clone();
                    (out, value)
                }
            };
            self.write(slot, value);
        }
        self.changed.fill(false);
        self.dirty = false;
        Ok(())
    }

    fn edge(&mut self, clock: Slot) -> Result<(), SimError> {
        self.settle()?;
        let v = &self.values;

        // Sample everything first.
        let mut reg_next = Vec::new();
        for (i, r) in self.regs.iter().enumerate() {
            let next = r.after_reset(v, &v[r.next]);
            if let Some(next) = on_edge(r.clock.edge(clock, v), next, &r.state) {
                reg_next.push((i, next));
            }
        }
        let mut mem_next = Vec::new();
        for (i, m) in self.mems.iter().enumerate() {
            mem_next.push((i, m.edge(clock, v)));
        }

        // Then commit.
        for (i, next) in reg_next {
            let out = self.regs[i].out;
            self.regs[i].state = next.clone();
            // An asynchronous reset is applied when the design settles.
            self.write(out, next);
        }
        for (i, (writes, reads)) in mem_next {
            for (a, w) in writes {
                self.mems[i].words[a] = w;
            }
            for (slot, w) in reads {
                self.write(slot, w);
            }
        }
        Ok(())
    }
}

/// The state after an edge that may or may not have reached the element, or
/// `None` if nothing changes.
fn on_edge(edge: Edge, next: Word, old: &Word) -> Option<Word> {
    match edge {
        Edge::Yes => Some(next),
        Edge::No => None,
        Edge::Maybe => Some(next.merge(old)),
    }
}

impl Clock {
    /// The clock at `slot`, whose gates are not resolved yet.
    fn at(slot: Slot) -> Self {
        Clock {
            port: slot,
            enables: Vec::new(),
        }
    }

    fn edge(&self, clock: Slot, v: &[Word]) -> Edge {
        if self.port != clock {
            return Edge::No;
        }
        let mut edge = Edge::Yes;
        for e in &self.enables {
            match v[*e].as_bool() {
                Some(true) => {}
                Some(false) => return Edge::No,
                None => edge = Edge::Maybe,
            }
        }
        edge
    }
}

impl Reg {
    /// `value`, unless the reset is asserted: the reset has priority.
    fn after_reset(&self, v: &[Word], value: &Word) -> Word {
        let Some(r) = &self.reset else {
            return value.clone();
        };
        match v[r.slot].as_bool() {
            Some(level) if level != r.active_low => v[r.value].clone(),
            Some(_) => value.clone(),
            None => value.merge(&v[r.value]),
        }
    }
}

type Updates = Vec<(usize, Word)>;

impl Memory {
    /// The word updates and the new read-port outputs of one edge.
    fn edge(&self, clock: Slot, v: &[Word]) -> (Updates, Updates) {
        let mut written: HashMap<usize, Word> = HashMap::new();
        for w in &self.writes {
            let edge = match (w.clock.edge(clock, v), v[w.enable].as_bool()) {
                (Edge::No, _) | (_, Some(false)) => continue,
                (Edge::Yes, Some(true)) => Edge::Yes,
                _ => Edge::Maybe,
            };
            let data = &v[w.data];
            match v[w.addr].as_index() {
                Some(a) if a >= self.words.len() => {}
                Some(a) => {
                    let new = match (written.get(&a), edge) {
                        (Some(other), Edge::Yes) if !self.last_wins => data.merge(other),
                        (_, Edge::Yes) => data.clone(),
                        (Some(other), _) => data.merge(other),
                        (None, _) => data.merge(&self.words[a]),
                    };
                    written.insert(a, new);
                }
                // The address is unspecified: any word may be written.
                None => {
                    for (a, old) in self.words.iter().enumerate() {
                        let new = written.get(&a).unwrap_or(old).merge(data);
                        written.insert(a, new);
                    }
                }
            }
        }
        let mut reads = Vec::new();
        for r in &self.reads {
            let word = match v[r.addr].as_index() {
                Some(a) if a < self.words.len() => match (self.policy, written.get(&a)) {
                    (ReadDuringWrite::WriteFirst, Some(new)) => new.clone(),
                    (ReadDuringWrite::Undefined, Some(new)) => Word::dont_care(new.bits().clone()),
                    _ => self.words[a].clone(),
                },
                _ => Word::undefined(self.width),
            };
            if let Some(word) = on_edge(r.clock.edge(clock, v), word, &v[r.out]) {
                reads.push((r.out, word));
            }
        }
        (written.into_iter().collect(), reads)
    }
}

fn nz(w: usize) -> NonZero<usize> {
    NonZero::new(w).expect("zero-width value")
}

struct Elaborator<'c> {
    ctx: &'c Context,
    modules: HashMap<String, ModuleOp>,
    defs: Vec<Def>,
    /// Initial value of each slot.
    values: Vec<Word>,
    /// A name for each slot, for messages.
    names: Vec<String>,
    regs: Vec<Reg>,
    mems: Vec<Memory>,
    wires: HashMap<String, Slot>,
}

impl Elaborator<'_> {
    fn run(mut self, top: &str) -> Result<Sim, SimError> {
        let module = *self
            .modules
            .get(top)
            .ok_or_else(|| SimError::NoModule(top.to_string()))?;
        let ports = module
            .ports(self.ctx)
            .map_err(|e| SimError::Invalid(e.to_string()))?;
        let mut inputs = Vec::new();
        for f in &ports.inputs {
            let slot = self.slot(f.ty, f.name.to_string())?;
            self.defs[slot] = Def::Input;
            inputs.push(Port {
                name: f.name.to_string(),
                slot,
                is_clock: f.ty.deref(self.ctx).downcast_ref::<ClockType>().is_some(),
            });
        }
        let args: Vec<Slot> = inputs.iter().map(|p| p.slot).collect();
        let outs = self.module(&module, "", &args)?;

        // Remove the aliases, so that a slot is read directly.
        let resolved = self.resolve_aliases()?;
        let at = |s: Slot| resolved[s];
        for def in &mut self.defs {
            match def {
                Def::Comb(_, args) => args.iter_mut().for_each(|a| *a = at(*a)),
                Def::AndInv(literals) => literals.iter_mut().for_each(|(a, _)| *a = at(*a)),
                Def::ClockGate { clock, enable } => {
                    *clock = at(*clock);
                    *enable = at(*enable);
                }
                _ => {}
            }
        }
        for r in &mut self.regs {
            r.next = at(r.next);
            r.clock.port = at(r.clock.port);
            if let Some(reset) = &mut r.reset {
                reset.slot = at(reset.slot);
                reset.value = at(reset.value);
            }
        }
        for m in &mut self.mems {
            for w in &mut m.writes {
                w.clock.port = at(w.clock.port);
                w.addr = at(w.addr);
                w.data = at(w.data);
                w.enable = at(w.enable);
            }
            for r in &mut m.reads {
                r.clock.port = at(r.clock.port);
                r.addr = at(r.addr);
            }
        }
        for s in self.wires.values_mut() {
            *s = at(*s);
        }

        // Follow every clock to its port.
        let defs = &self.defs;
        let names = &self.names;
        let trace = |c: &mut Clock| -> Result<(), SimError> {
            let mut seen = HashSet::new();
            loop {
                match &defs[c.port] {
                    Def::Input => return Ok(()),
                    Def::ClockGate { clock, enable } if seen.insert(c.port) => {
                        c.enables.push(*enable);
                        c.port = *clock;
                    }
                    _ => {
                        return Err(SimError::Unsupported(format!(
                            "the clock '{}', which does not come from a clock port,",
                            names[c.port]
                        )));
                    }
                }
            }
        };
        for r in &mut self.regs {
            trace(&mut r.clock)?;
        }
        for m in &mut self.mems {
            for w in &mut m.writes {
                trace(&mut w.clock)?;
            }
            for r in &mut m.reads {
                trace(&mut r.clock)?;
            }
        }

        let steps = self.schedule()?;
        let outputs = ports
            .outputs
            .iter()
            .zip(outs)
            .map(|(f, s)| Port {
                name: f.name.to_string(),
                slot: at(s),
                is_clock: false,
            })
            .collect();
        Ok(Sim {
            changed: vec![true; self.values.len()],
            dirty: true,
            values: self.values,
            steps,
            regs: self.regs,
            mems: self.mems,
            inputs,
            outputs,
            wires: self.wires,
        })
    }

    fn width(&self, ty: TypeHandle, what: &str) -> Result<usize, SimError> {
        let t = ty.deref(self.ctx);
        if let Some(i) = t.downcast_ref::<IntegerType>() {
            if i.width() > 0 {
                return Ok(i.width() as usize);
            }
        } else if t.downcast_ref::<ClockType>().is_some() || t.downcast_ref::<ResetType>().is_some()
        {
            return Ok(1);
        }
        Err(SimError::Unsupported(format!(
            "'{what}', which is not an integer, clock or reset,"
        )))
    }

    /// A new slot for a value of type `ty`. It starts unspecified.
    fn slot(&mut self, ty: TypeHandle, name: String) -> Result<Slot, SimError> {
        let w = self.width(ty, &name)?;
        Ok(self.raw_slot(w, name))
    }

    fn raw_slot(&mut self, width: usize, name: String) -> Slot {
        self.defs.push(Def::None);
        self.values.push(Word::undefined(width));
        self.names.push(name);
        self.defs.len() - 1
    }

    /// Elaborate one instance of `module`, whose inputs are the slots
    /// `args`. Returns the slots of its outputs.
    fn module(
        &mut self,
        module: &ModuleOp,
        path: &str,
        args: &[Slot],
    ) -> Result<Vec<Slot>, SimError> {
        let ctx = self.ctx;
        let ops: Vec<Ptr<Operation>> = module.get_body(ctx).deref(ctx).iter(ctx).collect();

        // The body is a graph region: a value may be used before the op that
        // defines it. So every result gets its slot first.
        let mut slots: HashMap<Value, Slot> = HashMap::new();
        for (i, a) in args.iter().enumerate() {
            slots.insert(module.get_input(ctx, i), *a);
        }
        let mut mems: HashMap<Value, usize> = HashMap::new();
        for &op in &ops {
            let name = format!("{path}{}", Operation::get_opid(op, ctx));
            let results: Vec<Value> = op.deref(ctx).results().collect();
            if let Some(mem) = Operation::get_op::<HLMemOp>(op, ctx) {
                mems.insert(mem.result(ctx), self.memory(&mem, &name)?);
                continue;
            }
            for r in results {
                let slot = self.slot(r.get_type(ctx), name.clone())?;
                slots.insert(r, slot);
            }
        }

        let mut outs = Vec::new();
        for &op in &ops {
            if Operation::is_op::<HLMemOp>(op, ctx) {
                continue;
            }
            let operands: Vec<Value> = op.deref(ctx).operands().collect();
            let slot_of = |v: Value| slots.get(&v).copied();
            let result = op.deref(ctx).results().next().and_then(slot_of);
            // Memory handles have no slot; the memory ops read them below.
            let arg = |i: usize| -> Result<Slot, SimError> {
                operands.get(i).copied().and_then(slot_of).ok_or_else(|| {
                    SimError::Unsupported(format!(
                        "operand {i} of {}{}",
                        path,
                        Operation::get_opid(op, ctx)
                    ))
                })
            };
            let invalid = |e: pliron::result::Error| SimError::Invalid(e.to_string());

            if Operation::is_op::<OutputOp>(op, ctx) {
                outs = (0..operands.len()).map(arg).collect::<Result<_, _>>()?;
            } else if let Some(write) = Operation::get_op::<HLMemWriteOp>(op, ctx) {
                let port = WritePort {
                    clock: Clock::at(arg(0)?),
                    addr: arg(2)?,
                    data: arg(3)?,
                    enable: arg(4)?,
                };
                let mem = mems[&write.memory(ctx)];
                self.mems[mem].writes.push(port);
            } else if let Some(inst) = Operation::get_op::<InstanceOp>(op, ctx) {
                let name = String::from(inst.instance_name(ctx).map_err(invalid)?);
                let callee: Identifier = inst.module_name(ctx).map_err(invalid)?.into();
                let callee = *self
                    .modules
                    .get(&callee.to_string())
                    .ok_or_else(|| SimError::NoModule(callee.to_string()))?;
                let args: Vec<Slot> = (0..operands.len()).map(arg).collect::<Result<_, _>>()?;
                let child = self.module(&callee, &format!("{path}{name}."), &args)?;
                for (r, out) in inst.results(ctx).into_iter().zip(child) {
                    self.defs[slots[&r]] = Def::Alias(out);
                }
            } else if let Some(out) = result {
                self.defs[out] = if let Some(c) = Operation::get_op::<ConstantOp>(op, ctx) {
                    self.values[out] = self.constant(&c)?;
                    Def::Const
                } else if let Some(w) = Operation::get_op::<WireOp>(op, ctx) {
                    let name = format!("{path}{}", String::from(w.name(ctx).map_err(invalid)?));
                    self.names[out] = name.clone();
                    self.wires.insert(name, out);
                    Def::Alias(arg(0)?)
                } else if Operation::is_op::<CompRegOp>(op, ctx) {
                    self.reg(out, arg(0)?, arg(1)?, None)
                } else if let Some(r) = Operation::get_op::<FirRegOp>(op, ctx) {
                    let polarity = String::from(r.reset_polarity(ctx).map_err(invalid)?);
                    let reset = Reset {
                        slot: arg(2)?,
                        value: arg(3)?,
                        is_async: r.is_async_reset(ctx).map_err(invalid)?,
                        active_low: polarity == "active_low",
                    };
                    self.reg(out, arg(0)?, arg(1)?, Some(reset))
                } else if Operation::is_op::<FromResetOp>(op, ctx)
                    || Operation::is_op::<ToResetOp>(op, ctx)
                {
                    Def::Alias(arg(0)?)
                } else if Operation::is_op::<ClockGateOp>(op, ctx) {
                    Def::ClockGate {
                        clock: arg(0)?,
                        enable: arg(1)?,
                    }
                } else if let Some(read) = Operation::get_op::<HLMemReadOp>(op, ctx) {
                    let port = ReadPort {
                        clock: Clock::at(arg(0)?),
                        addr: arg(2)?,
                        out,
                    };
                    let mem = mems[&read.memory(ctx)];
                    self.mems[mem].reads.push(port);
                    Def::ReadPort
                } else if let Some(node) = Operation::get_op::<AndInvOp>(op, ctx) {
                    let flags = node.inverted(ctx).map_err(invalid)?;
                    let literals = flags
                        .into_iter()
                        .enumerate()
                        .map(|(i, inv)| Ok((arg(i)?, inv)))
                        .collect::<Result<_, SimError>>()?;
                    Def::AndInv(literals)
                } else {
                    let f = CombFn::decode(ctx, op)
                        .map_err(|e| SimError::Unsupported(e.to_string()))?;
                    let args = (0..operands.len()).map(arg).collect::<Result<_, _>>()?;
                    Def::Comb(f, args)
                };
            } else {
                return Err(SimError::Unsupported(
                    Operation::get_opid(op, ctx).to_string(),
                ));
            }
        }
        Ok(outs)
    }

    fn constant(&self, c: &ConstantOp) -> Result<Word, SimError> {
        let ctx = self.ctx;
        let bits = c
            .get_attr_value(ctx)
            .ok_or_else(|| SimError::Invalid("hw.constant without a value".to_string()))?
            .value()
            .clone();
        let key: Identifier = "x_assumed"
            .try_into()
            .map_err(|_| SimError::Invalid("x_assumed".to_string()))?;
        let op = c.get_operation().deref(ctx);
        let assumed = op
            .attributes
            .get::<BoolAttr>(&key)
            .is_some_and(|a| bool::from(a.clone()));
        Ok(if assumed {
            Word::dont_care(bits)
        } else {
            Word::known(bits)
        })
    }

    fn reg(&mut self, out: Slot, clock: Slot, next: Slot, reset: Option<Reset>) -> Def {
        self.regs.push(Reg {
            out,
            clock: Clock::at(clock),
            next,
            reset,
            state: self.values[out].clone(),
        });
        Def::Reg(self.regs.len() - 1)
    }

    fn memory(&mut self, mem: &HLMemOp, name: &str) -> Result<usize, SimError> {
        let ctx = self.ctx;
        let ty = mem.result(ctx).get_type(ctx);
        let (depth, elem) = {
            let t = ty.deref(ctx);
            let m = t
                .downcast_ref::<MemoryType>()
                .ok_or_else(|| SimError::Invalid("seq.hlmem without a memory type".to_string()))?;
            (m.depth(), m.element_type())
        };
        let width = self.width(elem, name)?;
        let policy = mem
            .read_during_write(ctx)
            .map_err(|e| SimError::Invalid(e.to_string()))?;
        let policy = match String::from(policy).as_str() {
            "read-first" => ReadDuringWrite::ReadFirst,
            "write-first" => ReadDuringWrite::WriteFirst,
            _ => ReadDuringWrite::Undefined,
        };
        let last_wins = mem
            .write_conflict(ctx)
            .map_err(|e| SimError::Invalid(e.to_string()))?;
        let last_wins = String::from(last_wins) == "last-wins";
        let depth = usize::try_from(depth)
            .map_err(|_| SimError::Unsupported(format!("a memory of depth {depth}")))?;
        self.mems.push(Memory {
            width,
            policy,
            last_wins,
            words: vec![Word::undefined(width); depth],
            writes: Vec::new(),
            reads: Vec::new(),
        });
        Ok(self.mems.len() - 1)
    }

    /// The slot each slot stands for, after following aliases.
    fn resolve_aliases(&self) -> Result<Vec<Slot>, SimError> {
        let mut out = Vec::with_capacity(self.defs.len());
        for start in 0..self.defs.len() {
            let mut s = start;
            let mut hops = 0;
            while let Def::Alias(next) = self.defs[s] {
                s = next;
                hops += 1;
                if hops > self.defs.len() {
                    return Err(SimError::CombCycle(self.names[start].clone()));
                }
            }
            out.push(s);
        }
        Ok(out)
    }

    /// The combinational steps in dependency order. The search uses an
    /// explicit stack, because cones can be deep.
    fn schedule(&self) -> Result<Vec<Step>, SimError> {
        #[derive(Clone, Copy, PartialEq)]
        enum Mark {
            New,
            OnPath,
            Done,
        }
        let deps = |s: Slot| -> Vec<Slot> {
            match &self.defs[s] {
                Def::Comb(_, args) => args.clone(),
                Def::AndInv(literals) => literals.iter().map(|(a, _)| *a).collect(),
                Def::Reg(r) => match &self.regs[*r].reset {
                    Some(r) if r.is_async => vec![r.slot, r.value],
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            }
        };
        let mut mark = vec![Mark::New; self.defs.len()];
        let mut steps = Vec::new();
        for root in 0..self.defs.len() {
            if mark[root] != Mark::New {
                continue;
            }
            mark[root] = Mark::OnPath;
            let mut stack = vec![(root, deps(root))];
            while let Some((slot, pending)) = stack.last_mut() {
                let slot = *slot;
                if let Some(d) = pending.pop() {
                    match mark[d] {
                        Mark::Done => {}
                        Mark::OnPath => return Err(SimError::CombCycle(self.names[d].clone())),
                        Mark::New => {
                            mark[d] = Mark::OnPath;
                            stack.push((d, deps(d)));
                        }
                    }
                    continue;
                }
                mark[slot] = Mark::Done;
                stack.pop();
                match &self.defs[slot] {
                    Def::Comb(f, args) => steps.push(Step::Comb(slot, *f, args.clone())),
                    Def::AndInv(literals) => steps.push(Step::AndInv(slot, literals.clone())),
                    Def::Reg(r) if self.regs[*r].reset.as_ref().is_some_and(|r| r.is_async) => {
                        steps.push(Step::AsyncReg(*r));
                    }
                    _ => {}
                }
            }
        }
        Ok(steps)
    }
}
