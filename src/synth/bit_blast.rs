//! Splitting of words into bits: from [`Form::Synth`] to [`Form::BitBlasted`]
//! (`docs/synth_dialect.md`, "Canonical forms").
//!
//! An `iN` node becomes N nodes on `i1`. Routing (`comb.concat`,
//! `comb.extract`, `comb.replicate`) between nodes is followed to the bit it
//! selects, so none of it is left inside the network.

use std::collections::{HashMap, HashSet};

use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::Located,
    op::Op,
    operation::Operation,
    result::Result,
    r#type::{TypeHandle, Typed},
    utils::apint::APInt,
    value::Value,
    verify_error,
};

use super::{
    builder::index_attr,
    forms::{Form, check_block, is_register, is_word_source},
    ops::{AndInvOp, Literal},
};
use crate::{
    comb::{
        CombFn, ConcatOp, ExtractOp, ReplicateOp, eval::get_constant_value,
        types::get_integer_width,
    },
    hw::{ConstantOp, InstanceOp, OutputOp, cycles::check_comb_cycles},
};

/// Split every node in `block` into nodes on `i1`, and remove the routing
/// between them. Returns the number of ops that were replaced.
///
/// The block must verify and be in [`Form::Synth`], and is then in
/// [`Form::BitBlasted`]. A block that is already in that form is left as it
/// is. Ports, registers and instances keep their words: a `comb.extract`
/// takes each bit that is read from one, and a `comb.concat` makes each word
/// that one is given.
///
/// Every new node keeps the location and the attributes of the node it comes
/// from.
pub fn bit_blast(ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<usize> {
    // Following a cycle of routing ops would not end.
    check_comb_cycles(ctx, block)?;
    check_block(ctx, block, Form::Synth)?;
    if check_block(ctx, block, Form::BitBlasted).is_ok() {
        return Ok(0);
    }
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    let mut b = Blaster {
        ctx,
        block,
        nodes: HashMap::new(),
        extracts: HashMap::new(),
        words: HashMap::new(),
        constants: [None, None],
    };

    // The body is a graph, so a node may use one that comes later. Make all
    // the nodes first, with stand-in operands, and connect them afterwards.
    let nodes: Vec<AndInvOp> = ops
        .iter()
        .filter_map(|op| Operation::get_op::<AndInvOp>(*op, b.ctx))
        .collect();
    for node in &nodes {
        b.split(node)?;
    }
    for node in &nodes {
        b.connect(node)?;
    }
    for op in &ops {
        b.rewire_boundary(*op)?;
    }

    let replaced: Vec<Ptr<Operation>> = ops
        .into_iter()
        .filter(|op| {
            let split = Operation::get_op::<AndInvOp>(*op, b.ctx)
                .is_some_and(|node| b.nodes.contains_key(&node.result(b.ctx)));
            split || is_routing(b.ctx, *op) || Operation::is_op::<ConstantOp>(*op, b.ctx)
        })
        .chain(b.constants.iter().flatten().filter_map(Value::defining_op))
        .collect();
    Ok(erase_unused(ctx, &replaced))
}

pub(crate) fn is_routing(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<ConcatOp>(op, ctx)
        || Operation::is_op::<ExtractOp>(op, ctx)
        || Operation::is_op::<ReplicateOp>(op, ctx)
}

/// Erase the routing ops and constants in `block` that have no use. Returns
/// how many there were.
pub(crate) fn erase_unused_routing(ctx: &mut Context, block: Ptr<BasicBlock>) -> usize {
    let ops: Vec<Ptr<Operation>> = block
        .deref(ctx)
        .iter(ctx)
        .filter(|op| is_routing(ctx, *op) || Operation::is_op::<ConstantOp>(*op, ctx))
        .collect();
    erase_unused(ctx, &ops)
}

/// Erase the nodes, routing ops and constants in `block` that have no use.
#[cfg(feature = "netlist")]
pub(crate) fn erase_unused_nodes(ctx: &mut Context, block: Ptr<BasicBlock>) -> usize {
    let is_logic = |op: Ptr<Operation>| {
        is_routing(ctx, op)
            || Operation::is_op::<ConstantOp>(op, ctx)
            || Operation::is_op::<AndInvOp>(op, ctx)
    };
    let ops: Vec<Ptr<Operation>> = block
        .deref(ctx)
        .iter(ctx)
        .filter(|op| is_logic(*op))
        .collect();
    erase_unused(ctx, &ops)
}

/// Erase those of `ops`, which have one result each, that have no use, also
/// when their only users are among the erased ones. Returns how many.
fn erase_unused(ctx: &mut Context, ops: &[Ptr<Operation>]) -> usize {
    let unused = |ctx: &Context, op: Ptr<Operation>| !op.deref(ctx).get_result(0).is_used(ctx);
    let mut erasable: HashSet<Ptr<Operation>> = ops.iter().copied().collect();
    let mut pending: Vec<Ptr<Operation>> =
        ops.iter().copied().filter(|op| unused(ctx, *op)).collect();
    let mut count = 0usize;
    while let Some(op) = pending.pop() {
        if !erasable.remove(&op) {
            continue;
        }
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        Operation::erase(op, ctx);
        count = count.saturating_add(1);
        pending.extend(
            operands
                .iter()
                .filter_map(Value::defining_op)
                .filter(|def| erasable.contains(def) && unused(ctx, *def)),
        );
    }
    count
}

struct Blaster<'a> {
    ctx: &'a mut Context,
    block: Ptr<BasicBlock>,
    /// The bits of each node that was split, lowest first.
    nodes: HashMap<Value, Vec<Value>>,
    /// The bits taken from ports, registers and instances.
    extracts: HashMap<(Value, u32), Value>,
    /// The words made out of bits, by the value they replace.
    words: HashMap<Value, Value>,
    /// The bits 0 and 1.
    constants: [Option<Value>; 2],
}

impl Blaster<'_> {
    fn i1(&self) -> TypeHandle {
        IntegerType::get(self.ctx, 1, Signedness::Signless).into()
    }

    fn width(&self, v: Value) -> Result<u32> {
        get_integer_width(self.ctx, v.get_type(self.ctx))
    }

    fn constant(&mut self, one: bool) -> Value {
        let [zero, ones] = &self.constants;
        if let Some(v) = if one { ones } else { zero } {
            return *v;
        }
        let ty = IntegerType::get(self.ctx, 1, Signedness::Signless);
        let bits = APInt::from_u64(u64::from(one), awint::bw(1));
        let op = ConstantOp::new(self.ctx, IntegerAttr::new(ty, bits));
        op.get_operation().insert_at_front(self.block, self.ctx);
        let v = op.result(self.ctx);
        let [zero, ones] = &mut self.constants;
        *(if one { ones } else { zero }) = Some(v);
        v
    }

    /// Make one node for each bit of a node wider than one bit.
    fn split(&mut self, node: &AndInvOp) -> Result<()> {
        let result = node.result(self.ctx);
        let width = self.width(result)?;
        if width == 1 {
            return Ok(());
        }
        let stand_in = self.constant(false);
        let i1 = self.i1();
        let literals: Vec<Literal> = node
            .inverted(self.ctx)?
            .into_iter()
            .map(|inverted| (stand_in, inverted))
            .collect();
        let old = node.get_operation();
        let (loc, attributes) = {
            let old = old.deref(self.ctx);
            (old.loc(), old.attributes.clone())
        };
        let mut bits = Vec::new();
        for _ in 0..width {
            let bit = AndInvOp::new(self.ctx, &literals, i1);
            let op = bit.get_operation();
            op.insert_before(self.ctx, old);
            op.deref_mut(self.ctx).set_loc(loc.clone());
            op.deref_mut(self.ctx).attributes = attributes.clone();
            bits.push(bit.result(self.ctx));
        }
        self.nodes.insert(result, bits);
        Ok(())
    }

    /// Give the nodes made from `node`, or `node` itself, their operands.
    fn connect(&mut self, node: &AndInvOp) -> Result<()> {
        let result = node.result(self.ctx);
        let operands: Vec<Value> = node.get_operation().deref(self.ctx).operands().collect();
        let bits = match self.nodes.get(&result) {
            Some(bits) => bits.clone(),
            None => vec![result],
        };
        for (index, bit) in (0u32..).zip(bits) {
            let Some(op) = bit.defining_op() else {
                continue;
            };
            for (k, operand) in operands.iter().enumerate() {
                let operand = self.bit(*operand, index)?;
                Operation::replace_operand(op, self.ctx, k, operand);
            }
        }
        Ok(())
    }

    /// Bit `index` of `v`: a node, a constant, or a bit of a port, a register
    /// or an instance.
    fn bit(&mut self, mut v: Value, mut index: u32) -> Result<Value> {
        // This ends because the block has no combinational cycle.
        while let Some(op) = v.defining_op() {
            let loc = op.deref(self.ctx).loc();
            let missing = || verify_error!(loc.clone(), "synth: bit {} does not exist", index);
            if let Some(bits) = self.nodes.get(&v) {
                return bits.get(index as usize).copied().ok_or_else(missing);
            }
            if let Some(c) = get_constant_value(self.ctx, v) {
                if c.bw() == 1 {
                    return Ok(v);
                }
                let one = bit_of(&c, index).ok_or_else(missing)?;
                return Ok(self.constant(one));
            }
            if !is_routing(self.ctx, op) {
                break;
            }
            let f =
                CombFn::decode(self.ctx, op).map_err(|e| verify_error!(loc.clone(), "{}", e))?;
            let operands: Vec<Value> = op.deref(self.ctx).operands().collect();
            // The operand that holds the bit, and where.
            let mut found = None;
            match f {
                CombFn::Extract { low_bit, .. } => {
                    let low = u32::try_from(low_bit).ok();
                    let at = low.and_then(|low| low.checked_add(index));
                    found = operands.first().copied().zip(at);
                }
                CombFn::Replicate { .. } => {
                    if let Some(x) = operands.first() {
                        found = index.checked_rem(self.width(*x)?).map(|at| (*x, at));
                    }
                }
                // The first operand is the highest.
                CombFn::Concat => {
                    let mut at = index;
                    for x in operands.iter().rev() {
                        match at.checked_sub(self.width(*x)?) {
                            Some(rest) => at = rest,
                            None => {
                                found = Some((*x, at));
                                break;
                            }
                        }
                    }
                }
                _ => {}
            }
            (v, index) = found.ok_or_else(missing)?;
        }
        if self.width(v)? == 1 {
            return Ok(v);
        }
        if let Some(bit) = self.extracts.get(&(v, index)) {
            return Ok(*bit);
        }
        let (low, i1) = (index_attr(self.ctx, index), self.i1());
        let extract = ExtractOp::new(self.ctx, v, low, i1);
        let op = extract.get_operation();
        match v.defining_op() {
            Some(def) => {
                op.insert_after(self.ctx, def);
                let loc = def.deref(self.ctx).loc();
                op.deref_mut(self.ctx).set_loc(loc);
            }
            None => op.insert_at_front(self.block, self.ctx),
        }
        let bit = op.deref(self.ctx).get_result(0);
        self.extracts.insert((v, index), bit);
        Ok(bit)
    }

    /// Give a register, an instance or the output bits and words that do not
    /// pass through other routing.
    fn rewire_boundary(&mut self, op: Ptr<Operation>) -> Result<()> {
        let boundary = is_register(self.ctx, op)
            || Operation::is_op::<InstanceOp>(op, self.ctx)
            || Operation::is_op::<OutputOp>(op, self.ctx);
        if !boundary {
            return Ok(());
        }
        let operands: Vec<Value> = op.deref(self.ctx).operands().collect();
        for (k, v) in operands.into_iter().enumerate() {
            let is_integer = v
                .get_type(self.ctx)
                .deref(self.ctx)
                .downcast_ref::<IntegerType>()
                .is_some();
            // A clock or a reset, or a word that may stay.
            if !is_integer
                || is_word_source(self.ctx, self.block, v)
                || get_constant_value(self.ctx, v).is_some()
            {
                continue;
            }
            let new = if self.width(v)? == 1 {
                self.bit(v, 0)?
            } else {
                self.word(v, op)?
            };
            Operation::replace_operand(op, self.ctx, k, new);
        }
        Ok(())
    }

    /// `v` as a concatenation of bits, before `user`.
    fn word(&mut self, v: Value, user: Ptr<Operation>) -> Result<Value> {
        if let Some(word) = self.words.get(&v) {
            return Ok(*word);
        }
        let mut bits = Vec::new();
        for index in (0..self.width(v)?).rev() {
            bits.push(self.bit(v, index)?);
        }
        let concat = ConcatOp::new(self.ctx, bits, v.get_type(self.ctx));
        let op = concat.get_operation();
        op.insert_before(self.ctx, user);
        if let Some(def) = v.defining_op() {
            let loc = def.deref(self.ctx).loc();
            op.deref_mut(self.ctx).set_loc(loc);
        }
        let word = concat.result(self.ctx);
        self.words.insert(v, word);
        Ok(word)
    }
}

/// Bit `index` of `c`, or `None` if `c` is narrower.
pub(crate) fn bit_of(c: &APInt, index: u32) -> Option<bool> {
    let index = index as usize;
    if index >= c.bw() {
        return None;
    }
    let mut bytes = vec![0u8; c.bw().div_ceil(8)];
    c.to_u8_slice(&mut bytes);
    let byte = bytes.get(index / 8)?;
    Some(byte >> (index % 8) & 1 == 1)
}
