//! Mapping registers to flops (`docs/netlist_dialect.md`, "Mapping
//! registers").

use std::collections::HashMap;

use pliron::{
    builtin::{
        op_interfaces::SymbolOpInterface,
        types::{IntegerType, Signedness},
    },
    common_traits::Named,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::{Located, Location},
    op::Op,
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    value::Value,
    verify_err,
};

use super::{
    attributes::{ActiveLevel, CellClass, PinKind},
    cell::CellOp,
    flops::{Async, Flop, Role, choose, usable_flops},
    library::{CellDefOp, LibraryOp, area},
    names::InstanceNames,
    tie::TieOp,
};
use crate::{
    comb::{CombFn, ConcatOp, ExtractOp, eval::get_constant_value, types::get_integer_width},
    hw::ModuleOp,
    seq::{CompRegOp, FirRegOp, FromResetOp, ToResetOp},
    synth::{
        AndInvOp, Literal,
        bit_blast::{bit_of, erase_unused_routing},
        builder::index_attr,
    },
};

/// Replace each register in `module` by flops of `library`, one for each bit.
/// Returns the number of flops.
///
/// A bit gets the smallest flop that
/// - takes its input at the rising edge, which is when `seq` registers do, and
///   does nothing else with it: no scan input and no enable, for which there is
///   [`map_enables`](super::map_enables);
/// - has a pin that sets the state to the reset value of the bit, if the
///   register has an asynchronous reset, and no asynchronous pin otherwise.
///
/// A flop whose pin is active at the level of the reset is preferred. If there
/// is none, one inverter for each reset adapts it.
///
/// A register with a synchronous reset is an error:
/// [`lower_sync_resets`](crate::synth::lower_sync_resets) must make that reset
/// logic, before the logic is mapped. The module is in
/// [`NetlistForm::Partial`](super::NetlistForm::Partial) before and after. On
/// an error it is not changed.
///
/// Flop `k` of a register `count` is the instance `count_reg_k`, and drives the
/// net `count_k`. Without a name it is `reg_k`. An input bit that is constant
/// gets a `netlist.tie` without a cell.
pub fn map_registers(ctx: &mut Context, module: &ModuleOp, library: &LibraryOp) -> Result<usize> {
    map_registers_with(ctx, module, library, RegisterOptions::default())
}

/// How registers become flops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegisterOptions {
    /// Use only flops with scan pins, and tie these so that the flops work as if they had
    /// none. A later step can then connect the scan chain.
    pub scan: bool,
}

/// Like [`map_registers`], with a choice of flops.
pub fn map_registers_with(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    options: RegisterOptions,
) -> Result<usize> {
    let flops = usable_flops(ctx, library, options.scan)?;
    let mut plans = Vec::new();
    for op in module.get_body(ctx).deref(ctx).iter(ctx) {
        if let Some(plan) = Plan::new(ctx, op, &flops)? {
            plans.push(plan);
        }
    }
    replace_registers(ctx, module, library, &plans)
}

/// Put the flops of `plans` into `module`. Returns how many there are.
pub(super) fn replace_registers(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    plans: &[Plan],
) -> Result<usize> {
    let inverter = if plans.iter().any(Plan::needs_inverter) {
        let Some(cell) = smallest_inverter(ctx, library)? else {
            return verify_err!(
                module.loc(ctx),
                "a reset must be inverted, but library @{} has no inverter to use",
                library.get_symbol_name(ctx)
            );
        };
        Some(cell)
    } else {
        None
    };

    let mut mapper = Mapper {
        names: InstanceNames::new(ctx, module),
        ctx,
        library,
        inverter,
        inverted: HashMap::new(),
        ties: HashMap::new(),
        complements: HashMap::new(),
        replaced: HashMap::new(),
        count: 0,
    };
    for plan in plans {
        mapper.register(plan)?;
    }
    let count = mapper.count;
    let body = module.get_body(ctx);
    flatten_concats(ctx, module);
    erase_unused_routing(ctx, body);
    Ok(count)
}

/// The smallest cell that computes the inverse of its only input.
fn smallest_inverter(ctx: &Context, library: &LibraryOp) -> Result<Option<CellDefOp>> {
    let mut best: Option<(f64, CellDefOp)> = None;
    for def in library.cells(ctx) {
        if def.is_dont_use(ctx) || def.class(ctx)? != CellClass::Combinational {
            continue;
        }
        let Some(function) = def.function(ctx) else {
            continue;
        };
        let arguments: Vec<Value> = function.deref(ctx).arguments().collect();
        let yielded = def.yielded(ctx);
        let ([input], [output]) = (arguments.as_slice(), yielded.as_slice()) else {
            continue;
        };
        let node = output
            .defining_op()
            .and_then(|op| Operation::get_op::<AndInvOp>(op, ctx));
        let Some(node) = node else {
            continue;
        };
        let area = area(ctx, &def);
        let smaller = best.as_ref().is_none_or(|(least, _)| area < *least);
        if node.literals(ctx)? == [(*input, true)] && smaller {
            best = Some((area, def));
        }
    }
    Ok(best.map(|(_, def)| def))
}

/// A register, and what each of its bits becomes, lowest first.
pub(super) struct Plan {
    pub op: Ptr<Operation>,
    /// The level at which its reset is active, if it has one.
    reset: Option<ActiveLevel>,
    pub flops: Vec<Flop>,
    /// The data and the enable of each bit whose flop has an enable.
    pub holds: HashMap<usize, Hold>,
}

/// What a bit loads, and when. Otherwise it keeps its state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hold {
    pub data: Literal,
    pub enable: Literal,
}

impl Plan {
    /// A plan for `op`, or `None` if it is not a register.
    pub fn new(ctx: &Context, op: Ptr<Operation>, flops: &[Flop]) -> Result<Option<Self>> {
        let loc = op.deref(ctx).loc();
        let reset = if Operation::is_op::<CompRegOp>(op, ctx) {
            None
        } else if let Some(reg) = Operation::get_op::<FirRegOp>(op, ctx) {
            if !reg.is_async_reset(ctx)? {
                return verify_err!(
                    loc,
                    "a synchronous reset must become logic before registers are mapped \
                         (lower_sync_resets)"
                );
            }
            let Some(value) = get_constant_value(ctx, reg.reset_value(ctx)) else {
                return verify_err!(loc, "the reset value must be a constant");
            };
            let active = match String::from(reg.reset_polarity(ctx)?).as_str() {
                "active_low" => ActiveLevel::Low,
                _ => ActiveLevel::High,
            };
            Some((active, value))
        } else {
            return Ok(None);
        };
        let mut chosen = Vec::new();
        let result = op.deref(ctx).get_result(0);
        for bit in 0..get_integer_width(ctx, result.get_type(ctx))? {
            let wanted = match &reset {
                None => None,
                Some((active, value)) => {
                    let Some(value) = bit_of(value, bit) else {
                        return verify_err!(loc, "the reset value is narrower than the register");
                    };
                    Some(Async {
                        value,
                        active: *active,
                    })
                }
            };
            let Some(flop) = choose(flops, wanted, false) else {
                return verify_err!(
                    loc,
                    "the library has no flop for a register bit {}",
                    match wanted {
                        None => "without a reset",
                        Some(Async { value: false, .. }) => "with an asynchronous reset to 0",
                        Some(Async { value: true, .. }) => "with an asynchronous reset to 1",
                    }
                );
            };
            chosen.push(flop.clone());
        }
        Ok(Some(Plan {
            op,
            reset: reset.map(|(active, _)| active),
            flops: chosen,
            holds: HashMap::new(),
        }))
    }

    fn needs_inverter(&self) -> bool {
        self.reset.is_some_and(|level| {
            let mut pins = self.flops.iter().filter_map(|f| f.reset);
            pins.any(|pin| pin.active != level)
        })
    }
}

struct Mapper<'a> {
    ctx: &'a mut Context,
    library: &'a LibraryOp,
    names: InstanceNames,
    /// Present if any plan needs it.
    inverter: Option<CellDefOp>,
    /// The inverse of each reset that has been needed so far.
    inverted: HashMap<Value, Value>,
    ties: HashMap<bool, Value>,
    /// The inverse of each net of logic that has been needed so far.
    complements: HashMap<Value, Value>,
    /// The net of each bit of a register that is gone. The holds of the plans still name
    /// the old bits, as they were found before any register was replaced.
    replaced: HashMap<Value, Value>,
    count: usize,
}

impl Mapper<'_> {
    fn insert(&mut self, op: &impl Op, before: Ptr<Operation>, loc: &Location) {
        let op = op.get_operation();
        op.deref_mut(self.ctx).set_loc(loc.clone());
        op.insert_before(self.ctx, before);
    }

    fn register(&mut self, plan: &Plan) -> Result<()> {
        let at = plan.op;
        let loc = at.deref(self.ctx).loc();
        // The operands are read only now, because the registers before this one
        // have been replaced.
        let operands: Vec<Value> = at.deref(self.ctx).operands().collect();
        let (Some(clock), Some(input)) = (operands.first(), operands.get(1)) else {
            return verify_err!(loc, "a register must have a clock and an input");
        };
        let signal = plan.reset.and(operands.get(2).copied());
        let result = at.deref(self.ctx).get_result(0);
        let name = result.given_name(self.ctx).map(String::from);
        let inputs = self.input_bits(*input, at, &loc)?;
        let wide = plan.flops.len() > 1;
        let mut bits = Vec::new();
        for (index, (flop, data)) in plan.flops.iter().zip(inputs).enumerate() {
            let hold = plan.holds.get(&index).copied();
            let reset = match (signal, flop.reset) {
                (Some(signal), Some(pin)) if plan.reset != Some(pin.active) => {
                    Some(self.invert(signal, at, &loc)?)
                }
                _ => signal,
            };
            let mut nets = Vec::new();
            for role in &flop.roles {
                nets.extend(match role {
                    Role::Clock => Some(*clock),
                    Role::Reset => reset,
                    Role::Data => Some(match hold {
                        Some(hold) => self.literal(hold.data, at, &loc),
                        None => data,
                    }),
                    Role::Enable(level) => hold.map(|hold| {
                        let (enable, inverted) = hold.enable;
                        self.literal((enable, inverted == *level), at, &loc)
                    }),
                    Role::Constant(level) => Some(self.tie(*level, at, &loc)),
                });
            }
            let suffix = if wide {
                format!("_{index}")
            } else {
                String::new()
            };
            let instance = match &name {
                Some(name) => format!("{name}_reg{suffix}"),
                // Not "reg": OpenROAD writes a keyword without the escape that it needs.
                None => format!("flop{suffix}"),
            };
            let instance = self.names.named(&instance);
            let cell = CellOp::new(self.ctx, self.library, &flop.def, &instance, nets)?;
            self.insert(&cell, at, &loc);
            let net = cell.get_operation().deref(self.ctx).get_result(flop.output);
            if let Some(name) = &name {
                let name = format!("{name}{suffix}").as_str().try_into().ok();
                net.set_name(self.ctx, name);
            }
            bits.push(net);
            self.count = self.count.saturating_add(1);
        }
        self.replace(result, &bits, at)?;
        Operation::erase(at, self.ctx);
        Ok(())
    }

    /// A constant net. All of the same value are one.
    fn tie(&mut self, bit: bool, at: Ptr<Operation>, loc: &Location) -> Value {
        if let Some(net) = self.ties.get(&bit) {
            return *net;
        }
        let tie = TieOp::new(self.ctx, bit);
        self.insert(&tie, at, loc);
        let net = tie.result(self.ctx);
        self.ties.insert(bit, net);
        net
    }

    /// The net of a literal, with a node if it is inverted.
    fn literal(&mut self, (v, inverted): Literal, at: Ptr<Operation>, loc: &Location) -> Value {
        let v = self.replaced.get(&v).copied().unwrap_or(v);
        if !inverted {
            return v;
        }
        if let Some(net) = self.complements.get(&v) {
            return *net;
        }
        let node = AndInvOp::new(self.ctx, &[(v, true)], v.get_type(self.ctx));
        self.insert(&node, at, loc);
        let net = node.result(self.ctx);
        self.complements.insert(v, net);
        net
    }

    /// The bits of `v`, which goes into a register, lowest first.
    fn input_bits(&mut self, v: Value, at: Ptr<Operation>, loc: &Location) -> Result<Vec<Value>> {
        let width = get_integer_width(self.ctx, v.get_type(self.ctx))?;
        if let Some(constant) = get_constant_value(self.ctx, v) {
            let mut bits = Vec::new();
            for bit in (0..width).filter_map(|i| bit_of(&constant, i)) {
                bits.push(self.tie(bit, at, loc));
            }
            return Ok(bits);
        }
        if width == 1 {
            return Ok(vec![v]);
        }
        let concat = v
            .defining_op()
            .filter(|op| Operation::is_op::<ConcatOp>(*op, self.ctx));
        if let Some(op) = concat {
            // The first operand is the highest.
            let operands: Vec<Value> = op.deref(self.ctx).operands().collect();
            let mut bits = Vec::new();
            for operand in operands.into_iter().rev() {
                bits.extend(self.input_bits(operand, at, loc)?);
            }
            return Ok(bits);
        }
        let i1 = PinKind::Data.net_type(self.ctx);
        let mut bits = Vec::new();
        for low in 0..width {
            let low = index_attr(self.ctx, low);
            let bit = ExtractOp::new(self.ctx, v, low, i1);
            self.insert(&bit, at, loc);
            bits.push(bit.result(self.ctx));
        }
        Ok(bits)
    }

    /// The inverse of `reset`. The first use makes the inverter, and the others
    /// share it.
    fn invert(&mut self, reset: Value, at: Ptr<Operation>, loc: &Location) -> Result<Value> {
        if let Some(inverted) = self.inverted.get(&reset) {
            return Ok(*inverted);
        }
        let Some(inverter) = self.inverter else {
            return verify_err!(loc.clone(), "no inverter was chosen for a reset");
        };
        let level = FromResetOp::new(self.ctx, reset);
        self.insert(&level, at, loc);
        let level = level.result(self.ctx);
        let instance = match reset.given_name(self.ctx) {
            Some(name) => format!("{name}_inv"),
            None => "reset_inv".to_string(),
        };
        let instance = self.names.named(&instance);
        let cell = CellOp::new(self.ctx, self.library, &inverter, &instance, vec![level])?;
        self.insert(&cell, at, loc);
        let level = cell.get_operation().deref(self.ctx).get_result(0);
        let inverted = ToResetOp::new(self.ctx, level);
        self.insert(&inverted, at, loc);
        let inverted = inverted.result(self.ctx);
        self.inverted.insert(reset, inverted);
        Ok(inverted)
    }

    /// Let everything that reads the register `old` read `bits`.
    fn replace(&mut self, old: Value, bits: &[Value], at: Ptr<Operation>) -> Result<()> {
        if let [bit] = bits {
            old.replace_all_uses_with(self.ctx, bit);
            self.replaced.insert(old, *bit);
            return Ok(());
        }
        let users: Vec<Ptr<Operation>> = old
            .uses(self.ctx)
            .into_iter()
            .map(|u| u.user_op())
            .collect();
        for user in users {
            if !Operation::is_op::<ExtractOp>(user, self.ctx) {
                continue;
            }
            let part = match CombFn::decode(self.ctx, user) {
                Ok(CombFn::Extract { low_bit, width }) => {
                    let end = low_bit.saturating_add(width);
                    bits.get(low_bit..end).map(<[Value]>::to_vec)
                }
                _ => None,
            };
            let loc = user.deref(self.ctx).loc();
            let Some(part) = part else {
                return verify_err!(loc, "comb.extract reads outside of its register");
            };
            let new = match part.as_slice() {
                [bit] => *bit,
                part => self.concat(part, at)?,
            };
            let result = user.deref(self.ctx).get_result(0);
            result.replace_all_uses_with(self.ctx, &new);
            self.replaced.insert(result, new);
            Operation::erase(user, self.ctx);
        }
        if old.is_used(self.ctx) {
            let word = self.concat(bits, at)?;
            old.replace_all_uses_with(self.ctx, &word);
        }
        Ok(())
    }

    /// The word with these bits, lowest first.
    fn concat(&mut self, bits: &[Value], at: Ptr<Operation>) -> Result<Value> {
        let loc = at.deref(self.ctx).loc();
        let high_first: Vec<Value> = bits.iter().rev().copied().collect();
        let ty = word_type(self.ctx, bits.len());
        let concat = ConcatOp::new(self.ctx, high_first, ty);
        self.insert(&concat, at, &loc);
        Ok(concat.result(self.ctx))
    }
}

fn word_type(ctx: &Context, width: usize) -> TypeHandle {
    let width = u32::try_from(width).unwrap_or(u32::MAX);
    IntegerType::get(ctx, width, Signedness::Signless).into()
}

/// Make each `comb.concat` read bits directly, not through another one: words
/// feed only ports, registers and instances.
pub(super) fn flatten_concats(ctx: &mut Context, module: &ModuleOp) {
    let is_concat = |ctx: &Context, op| Operation::is_op::<ConcatOp>(op, ctx);
    let body = module.get_body(ctx).deref(ctx);
    let concats: Vec<Ptr<Operation>> = body.iter(ctx).filter(|op| is_concat(ctx, *op)).collect();
    drop(body);
    for op in concats {
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        let mut flat = Vec::new();
        let mut stack: Vec<Value> = operands.iter().rev().copied().collect();
        while let Some(v) = stack.pop() {
            match v.defining_op().filter(|def| is_concat(ctx, *def)) {
                Some(def) => {
                    let inner: Vec<Value> = def.deref(ctx).operands().collect();
                    stack.extend(inner.into_iter().rev());
                }
                None => flat.push(v),
            }
        }
        if flat == operands {
            continue;
        }
        let old = op.deref(ctx).get_result(0);
        let ty = old.get_type(ctx);
        let new = ConcatOp::new(ctx, flat, ty);
        new.get_operation().insert_before(ctx, op);
        let loc = op.deref(ctx).loc();
        new.get_operation().deref_mut(ctx).set_loc(loc);
        let new = new.result(ctx);
        old.replace_all_uses_with(ctx, &new);
        // The old one has no use now. It is erased with the other routing.
    }
}
