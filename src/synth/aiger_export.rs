//! From a strict AIG in the IR to an [`Aig`], for checking
//! (`docs/synth_dialect.md`, "To AIGER").

use std::collections::HashMap;

use pliron::{
    common_traits::Named, context::Context, linked_list::ContainsLinkedList, location::Located,
    op::Op, operation::Operation, result::Result, r#type::Typed, value::Value, verify_err,
    verify_error,
};

use super::{
    aiger::{Aig, AigLit, AigOutput, AigerError, Latch, LatchInit},
    bit_blast::bit_of,
    forms::{Form, check_form},
    ops::AndInvOp,
    strict_aig::operands_first,
};
use crate::{
    comb::{CombFn, ConcatOp, ExtractOp, eval::get_constant_value, types::get_integer_width},
    hw::{InstanceOp, ModuleOp, OutputOp, compute_type_bitwidth},
    seq::{ClockGateOp, ClockType, CompRegOp, FirRegOp, FromResetOp, ToResetOp},
};

/// What the latches of an exported module hold before the first clock edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialState {
    /// Unknown, which is what `seq` registers hold.
    Unknown,
    /// The reset value. A register without a reset is still unknown. This is
    /// the state after a reset, for a check that starts there.
    Reset,
}

/// Convert `module` to an and-inverter graph.
///
/// - Each bit of a port is an input or an output, and each bit of a register
///   a latch, lowest bit first. Bit `k` of `a` has the name `a[k]`, or `a` if
///   that is its only bit.
/// - Each node with two operands is an AND. One with a single operand is not:
///   it only sets the inversion on the edges that leave it.
/// - A reset becomes logic: the next state is the reset value while the reset
///   is active. So whether it is asynchronous is lost, and the graph is for
///   checking only. The ANDs for this come after all the others.
/// - The clock is implicit, so its port is not an input.
///
/// The module must be in [`Form::StrictAig`], without instances, clock
/// outputs, clock gates, or registers on different clocks.
pub fn module_to_aig(ctx: &Context, module: &ModuleOp, initial: InitialState) -> Result<Aig> {
    check_form(ctx, module, Form::StrictAig)?;
    let body = module.get_body(ctx);
    let loc = module.get_operation().deref(ctx).loc();
    let to_ir = |e: AigerError| verify_error!(loc.clone(), "AIGER: {}", e);
    let ports = module.ports(ctx)?;
    let is_clock = |v: Value| {
        let ty = v.get_type(ctx);
        ty.deref(ctx).downcast_ref::<ClockType>().is_some()
    };

    let mut aig = Aig::default();
    // The literal of each bit of the values that have been reached.
    let mut bits: HashMap<Value, Vec<AigLit>> = HashMap::new();
    let literal = |var: u32| to_literal(var).map_err(to_ir);

    let args: Vec<Value> = body.deref(ctx).arguments().collect();
    for (arg, port) in args.into_iter().zip(&ports.inputs) {
        if is_clock(arg) {
            continue;
        }
        let mut lits = Vec::new();
        for name in bit_names(Some(port.name.as_ref()), width(ctx, arg)) {
            lits.push(literal(aig.input_var(aig.inputs.len()).map_err(to_ir)?)?);
            aig.inputs.push(name);
        }
        bits.insert(arg, lits);
    }

    // All the inputs come before the first latch, and all the latches before
    // the first AND.
    let mut registers: Vec<Register> = Vec::new();
    for op in body.deref(ctx).iter(ctx) {
        let loc = op.deref(ctx).loc();
        if Operation::is_op::<InstanceOp>(op, ctx) {
            return verify_err!(
                loc,
                "AIGER has no hierarchy: an hw.instance must be flattened first"
            );
        }
        if Operation::is_op::<ClockGateOp>(op, ctx) {
            return verify_err!(
                loc,
                "AIGER has no gated clocks: a register behind a seq.clock_gate would load at every \
                 step"
            );
        }
        let Some(register) = Register::new(ctx, op)? else {
            continue;
        };
        if let Some(first) = registers.first()
            && first.clock != register.clock
        {
            return verify_err!(
                loc,
                "AIGER has a single clock, but this register is on another one"
            );
        }
        let name = register.result.given_name(ctx);
        let name = name.as_ref().map(|n| n.as_ref());
        let mut lits = Vec::new();
        for (index, name) in (0u32..).zip(bit_names(name, width(ctx, register.result))) {
            lits.push(literal(aig.latch_var(aig.latches.len()).map_err(to_ir)?)?);
            let value = register
                .reset
                .as_ref()
                .and_then(|r| bit_of(&r.value, index));
            aig.latches.push(Latch {
                // Set below.
                next: AigLit::FALSE,
                init: match value {
                    Some(true) if initial == InitialState::Reset => LatchInit::One,
                    Some(false) if initial == InitialState::Reset => LatchInit::Zero,
                    _ => LatchInit::Unknown,
                },
                name,
            });
        }
        bits.insert(register.result, lits);
        registers.push(register);
    }

    let mut e = Exporter { ctx, aig, bits };
    for node in operands_first(ctx, body) {
        e.node(&node)?;
    }

    let mut nexts = Vec::new();
    for register in &registers {
        let inputs = e.bits(register.input)?;
        let Some(reset) = &register.reset else {
            nexts.extend(inputs);
            continue;
        };
        let active = e.bit(reset.signal)?.invert_if(!reset.active_high);
        for (index, d) in (0u32..).zip(inputs) {
            let Some(one) = bit_of(&reset.value, index) else {
                return verify_err!(loc, "the reset value is narrower than the register");
            };
            // d & ~active, or d | active.
            let and = e.and(d.invert_if(one), !active).map_err(to_ir)?;
            nexts.push(and.invert_if(one));
        }
    }
    for (latch, next) in e.aig.latches.iter_mut().zip(nexts) {
        latch.next = next;
    }

    let Some(output) = body
        .deref(ctx)
        .get_terminator(ctx)
        .filter(|op| Operation::is_op::<OutputOp>(*op, ctx))
    else {
        return verify_err!(loc, "hw.module body must end with hw.output");
    };
    let values: Vec<Value> = output.deref(ctx).operands().collect();
    for (v, port) in values.into_iter().zip(&ports.outputs) {
        if is_clock(v) {
            return verify_err!(loc, "AIGER cannot have a clock output ({})", port.name);
        }
        let lits = e.bits(v)?;
        let names = bit_names(Some(port.name.as_ref()), width(ctx, v));
        for (lit, name) in lits.into_iter().zip(names) {
            e.aig.outputs.push(AigOutput { lit, name });
        }
    }
    e.aig.check().map_err(to_ir)?;
    Ok(e.aig)
}

fn to_literal(var: u32) -> core::result::Result<AigLit, AigerError> {
    AigLit::new(var).ok_or_else(|| AigerError::Invalid("too many variables".into()))
}

/// The width of an integer or a reset.
fn width(ctx: &Context, v: Value) -> u32 {
    let width = compute_type_bitwidth(ctx, v.get_type(ctx));
    width.and_then(|w| u32::try_from(w).ok()).unwrap_or(1)
}

fn bit_names(name: Option<&str>, width: u32) -> impl Iterator<Item = Option<String>> {
    (0..width).map(move |bit| {
        name.map(|name| match width {
            1 => name.to_string(),
            _ => format!("{name}[{bit}]"),
        })
    })
}

struct Reset {
    signal: Value,
    value: pliron::utils::apint::APInt,
    active_high: bool,
}

struct Register {
    clock: Value,
    input: Value,
    result: Value,
    reset: Option<Reset>,
}

impl Register {
    /// `op` as a register, or `None` if it is not one.
    fn new(ctx: &Context, op: pliron::context::Ptr<Operation>) -> Result<Option<Self>> {
        if let Some(reg) = Operation::get_op::<CompRegOp>(op, ctx) {
            return Ok(Some(Register {
                clock: reg.clock(ctx),
                input: reg.input(ctx),
                result: reg.result(ctx),
                reset: None,
            }));
        }
        let Some(reg) = Operation::get_op::<FirRegOp>(op, ctx) else {
            return Ok(None);
        };
        let Some(value) = get_constant_value(ctx, reg.reset_value(ctx)) else {
            return verify_err!(op.deref(ctx).loc(), "the reset value must be a constant");
        };
        Ok(Some(Register {
            clock: reg.clock(ctx),
            input: reg.input(ctx),
            result: reg.result(ctx),
            reset: Some(Reset {
                signal: reg.reset(ctx),
                value,
                active_high: String::from(reg.reset_polarity(ctx)?) == "active_high",
            }),
        }))
    }
}

struct Exporter<'a> {
    ctx: &'a Context,
    aig: Aig,
    bits: HashMap<Value, Vec<AigLit>>,
}

impl Exporter<'_> {
    fn and(&mut self, a: AigLit, b: AigLit) -> core::result::Result<AigLit, AigerError> {
        let var = self.aig.and_var(self.aig.ands.len())?;
        self.aig.ands.push([a.max(b), a.min(b)]);
        to_literal(var)
    }

    /// Add `node`, whose operands have been added.
    fn node(&mut self, node: &AndInvOp) -> Result<()> {
        let loc = node.get_operation().deref(self.ctx).loc();
        let mut lits = Vec::new();
        for (v, inverted) in node.literals(self.ctx)? {
            lits.push(self.bit(v)?.invert_if(inverted));
        }
        let lit = match lits.as_slice() {
            [a] => *a,
            [a, b] => self
                .and(*a, *b)
                .map_err(|e| verify_error!(loc, "AIGER: {}", e))?,
            _ => return verify_err!(loc, "a strict AIG allows at most two operands"),
        };
        self.bits.insert(node.result(self.ctx), vec![lit]);
        Ok(())
    }

    fn bit(&self, v: Value) -> Result<AigLit> {
        match self.bits(v)?.as_slice() {
            [lit] => Ok(*lit),
            lits => verify_err!(v.loc(self.ctx), "expected one bit, found {}", lits.len()),
        }
    }

    /// The bits of `v`, lowest first. The routing ops do not nest much,
    /// because a strict AIG has them only next to ports and registers.
    fn bits(&self, v: Value) -> Result<Vec<AigLit>> {
        let ctx = self.ctx;
        if let Some(bits) = self.bits.get(&v) {
            return Ok(bits.clone());
        }
        let missing = || verify_error!(v.loc(ctx), "AIGER: a value has no bits");
        let op = v.defining_op().ok_or_else(missing)?;
        if let Some(c) = get_constant_value(ctx, v) {
            let bits = (0..get_integer_width(ctx, v.get_type(ctx))?).map(|i| bit_of(&c, i));
            let bits: Option<Vec<bool>> = bits.collect();
            let bits = bits.ok_or_else(missing)?;
            return Ok(bits.into_iter().map(AigLit::constant).collect());
        }
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        if Operation::is_op::<ConcatOp>(op, ctx) {
            // The first operand is the highest.
            let mut bits = Vec::new();
            for x in operands.into_iter().rev() {
                bits.extend(self.bits(x)?);
            }
            return Ok(bits);
        }
        // These are the same net under another type.
        if (Operation::is_op::<FromResetOp>(op, ctx) || Operation::is_op::<ToResetOp>(op, ctx))
            && let Some(x) = operands.first()
        {
            return self.bits(*x);
        }
        if Operation::is_op::<ExtractOp>(op, ctx)
            && let Ok(CombFn::Extract { low_bit, width }) = CombFn::decode(ctx, op)
            && let Some(x) = operands.first()
        {
            let end = low_bit.checked_add(width).ok_or_else(missing)?;
            let bits = self.bits(*x)?;
            return Ok(bits.get(low_bit..end).ok_or_else(missing)?.to_vec());
        }
        Err(missing())
    }
}
