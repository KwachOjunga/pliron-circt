//! Limiting the fanout of nets with buffers (`docs/netlist_dialect.md`,
//! "Constants and fanout").

use std::{collections::HashMap, num::NonZero};

use pliron::{
    arg_err,
    builtin::op_interfaces::SymbolOpInterface,
    common_traits::Named,
    context::{Context, Ptr},
    linked_list::ContainsLinkedList,
    location::{Located, Location},
    op::Op,
    operation::Operation,
    result::Result,
    r#type::Typed,
    value::Value,
};

use super::{
    attributes::{CellClass, PinKind},
    cell::CellOp,
    library::{CellDefOp, LibraryOp},
    names::InstanceNames,
};
use crate::{
    comb::{CombFn, ExtractOp},
    hw::ModuleOp,
    seq::{FromResetOp, ToResetOp},
};

/// Put buffers into `module` until no data or reset net has more than
/// `max_fanout` readers. Returns the number of buffers.
///
/// A net with too many readers gets a tree of instances of `buffer`, a cell of
/// `library`, in which every reader is equally deep. The readers of a net are the
/// pins of cells, the ports of instances, and the outputs of the module. What
/// `seq.from_reset` and `seq.to_reset` give is the same net, and is counted with
/// it.
///
/// Clocks are left alone, because place and route builds a clock tree, which
/// balances the arrival at every flop. Which readers share a buffer follows only
/// their order in the module, as nothing is known here of where they will be.
/// The caller names the buffer, since the library in the IR does not say how
/// much a cell can drive.
///
/// `max_fanout` must be at least 2: a buffer for each reader never ends.
pub fn buffer_fanout(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    buffer: &str,
    max_fanout: usize,
) -> Result<usize> {
    let loc = module.loc(ctx);
    let max = match NonZero::new(max_fanout) {
        Some(max) if max_fanout >= 2 => max,
        _ => return arg_err!(loc, "the maximal fanout must be at least 2"),
    };
    let def = buffer_cell(ctx, library, buffer, &loc)?;
    let nets = all_nets(ctx, module);
    let limits: Vec<(Value, NonZero<usize>)> = nets.into_iter().map(|net| (net, max)).collect();
    add_buffers(ctx, module, library, def, &limits)
}

/// Halve the readers of each of `nets`, which come with the number of their readers: two
/// buffers read the net, and drive half of them each. A net with fewer than three readers
/// stays as it is. Returns the number of buffers.
pub(super) fn split_nets(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    buffer: &str,
    nets: &[(Value, usize)],
) -> Result<usize> {
    let def = buffer_cell(ctx, library, buffer, &module.loc(ctx))?;
    let half = |(net, readers): &(Value, usize)| {
        let half = NonZero::new(readers.div_ceil(2)).filter(|h| h.get() >= 2)?;
        Some((*net, half))
    };
    let limits: Vec<(Value, NonZero<usize>)> = nets.iter().filter_map(half).collect();
    add_buffers(ctx, module, library, def, &limits)
}

/// The definition of the cell `buffer`, which must be a data buffer to use.
fn buffer_cell(
    ctx: &Context,
    library: &LibraryOp,
    buffer: &str,
    loc: &Location,
) -> Result<CellDefOp> {
    let Some(def) = library.cell(ctx, buffer) else {
        return arg_err!(
            loc.clone(),
            "library @{} has no cell '{}'",
            library.get_symbol_name(ctx),
            buffer
        );
    };
    let pins = def.pins(ctx)?.into_iter().filter(|p| !p.kind.is_supply());
    let is_data = pins.map(|p| p.kind).all(|k| k == PinKind::Data);
    if def.class(ctx)? != CellClass::Buffer || !is_data || def.is_dont_use(ctx) {
        return arg_err!(loc.clone(), "cell '{}' is not a data buffer to use", buffer);
    }
    Ok(def)
}

/// The nets of `module`, in its order.
fn all_nets(ctx: &Context, module: &ModuleOp) -> Vec<Value> {
    let body = module.get_body(ctx);
    let mut nets: Vec<Value> = body.deref(ctx).arguments().collect();
    for op in body.deref(ctx).iter(ctx) {
        if !is_alias(ctx, op) {
            nets.extend(op.deref(ctx).results());
        }
    }
    nets
}

/// Put buffers at each of `limits`, a net and the most readers that it may have.
fn add_buffers(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    def: CellDefOp,
    limits: &[(Value, NonZero<usize>)],
) -> Result<usize> {
    let body = module.get_body(ctx);
    let ops: Vec<Ptr<Operation>> = body.deref(ctx).iter(ctx).collect();
    let Some(end) = ops.last().copied() else {
        return Ok(0);
    };
    // The order of the uses of a value is not fixed, but that of the ops is.
    let positions: HashMap<Ptr<Operation>, usize> = ops.into_iter().zip(0..).collect();
    let names = InstanceNames::new(ctx, module);
    let nets = all_nets(ctx, module);
    merge_extracts(ctx, &nets);
    let mut b = Buffers {
        ctx,
        library,
        def,
        end,
        positions,
        names,
        count: 0,
    };
    for (net, max) in limits {
        b.net(*net, *max)?;
    }
    let count = b.count;
    erase_unused_aliases(ctx, module);
    Ok(count)
}

/// Whether `op` only gives a net another type.
fn is_alias(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<FromResetOp>(op, ctx) || Operation::is_op::<ToResetOp>(op, ctx)
}

/// Let one `comb.extract` read each bit of a word, so that all the readers of
/// the bit are found on one value.
fn merge_extracts(ctx: &mut Context, nets: &[Value]) {
    let mut first: HashMap<(Value, usize, usize), Value> = HashMap::new();
    for net in nets {
        let Some(op) = net.defining_op() else {
            continue;
        };
        let Some(extract) = Operation::get_op::<ExtractOp>(op, ctx) else {
            continue;
        };
        if let Ok(CombFn::Extract { low_bit, width }) = CombFn::decode(ctx, op) {
            let key = (extract.val(ctx), low_bit, width);
            let kept = *first.entry(key).or_insert(*net);
            if kept != *net {
                // This one has no use now, and so gets no buffer.
                net.replace_all_uses_with(ctx, &kept);
            }
        }
    }
}

/// Erase the conversions that nothing reads any more, and the unused extracts.
fn erase_unused_aliases(ctx: &mut Context, module: &ModuleOp) {
    let body = module.get_body(ctx);
    let mut pending: Vec<Ptr<Operation>> = body
        .deref(ctx)
        .iter(ctx)
        .filter(|op| is_alias(ctx, *op))
        .collect();
    while let Some(op) = pending.pop() {
        let unused = !op.deref(ctx).get_result(0).is_used(ctx);
        if unused {
            let source = op.deref(ctx).get_operand(0).defining_op();
            Operation::erase(op, ctx);
            pending.retain(|other| *other != op);
            pending.extend(source.filter(|def| is_alias(ctx, *def)));
        }
    }
    crate::synth::bit_blast::erase_unused_routing(ctx, body);
}

/// Operand `index` of `op`, which reads a net.
#[derive(Clone, Copy)]
struct Reader {
    op: Ptr<Operation>,
    index: usize,
}

struct Buffers<'a> {
    ctx: &'a mut Context,
    library: &'a LibraryOp,
    def: CellDefOp,
    /// The terminator. Buffers go before it.
    end: Ptr<Operation>,
    positions: HashMap<Ptr<Operation>, usize>,
    names: InstanceNames,
    count: usize,
}

impl Buffers<'_> {
    /// Whether `v` is a single net that may be buffered.
    fn is_net(&self, v: Value) -> bool {
        let ty = v.get_type(self.ctx);
        let kinds = [PinKind::Data, PinKind::AsyncReset];
        kinds.iter().any(|k| k.net_type(self.ctx) == ty)
    }

    /// Who reads `net`, also under another type, in the order of the module.
    fn readers(&self, net: Value) -> Vec<Reader> {
        let ctx = &*self.ctx;
        let mut readers = Vec::new();
        let mut names = vec![net];
        while let Some(v) = names.pop() {
            let mut users: Vec<Ptr<Operation>> =
                v.uses(ctx).into_iter().map(|u| u.user_op()).collect();
            // An op that reads the net twice is here twice.
            users.sort_by_key(|op| self.positions.get(op));
            users.dedup();
            for op in users {
                if is_alias(ctx, op) {
                    names.push(op.deref(ctx).get_result(0));
                    continue;
                }
                let operands = op.deref(ctx).operands().enumerate().collect::<Vec<_>>();
                let same = operands.into_iter().filter(|(_, x)| *x == v);
                readers.extend(same.map(|(index, _)| Reader { op, index }));
            }
        }
        readers.sort_by_key(|r| (self.positions.get(&r.op), r.index));
        readers
    }

    fn net(&mut self, net: Value, max: NonZero<usize>) -> Result<()> {
        if !self.is_net(net) {
            return Ok(());
        }
        let mut readers = self.readers(net);
        if readers.len() <= max.get() {
            return Ok(());
        }
        let level = self.as_level(net);
        let name = match net.given_name(self.ctx) {
            Some(name) => format!("{name}_buf"),
            None => "fanout_buf".to_string(),
        };
        // From the readers towards the driver. Each round makes the buffers that
        // the next round has to drive.
        while readers.len() > max.get() {
            let groups = readers.len().div_ceil(max.get());
            let mut next = Vec::new();
            let mut rest = readers.as_slice();
            for left in (1..=groups).rev() {
                // The groups differ by at most one reader.
                let (group, others) = rest.split_at(rest.len().div_ceil(left));
                rest = others;
                let op = self.buffer(level, &name)?;
                self.drive(op, group);
                next.push(Reader { op, index: 0 });
            }
            readers = next;
        }
        Ok(())
    }

    /// `net` as an `i1`.
    fn as_level(&mut self, net: Value) -> Value {
        if net.get_type(self.ctx) == PinKind::Data.net_type(self.ctx) {
            return net;
        }
        let level = FromResetOp::new(self.ctx, net);
        level.get_operation().insert_before(self.ctx, self.end);
        level.result(self.ctx)
    }

    /// A buffer that reads `level`.
    fn buffer(&mut self, level: Value, name: &str) -> Result<Ptr<Operation>> {
        let name = self.names.named(name);
        let cell = CellOp::new(self.ctx, self.library, &self.def, &name, vec![level])?;
        let op = cell.get_operation();
        op.insert_before(self.ctx, self.end);
        let loc = level.loc(self.ctx);
        op.deref_mut(self.ctx).set_loc(loc);
        self.count = self.count.saturating_add(1);
        Ok(op)
    }

    /// Let the buffer `op` drive `readers`.
    fn drive(&mut self, op: Ptr<Operation>, readers: &[Reader]) {
        let level = op.deref(self.ctx).get_result(0);
        let mut reset: Option<Value> = None;
        for reader in readers {
            let old = reader.op.deref(self.ctx).get_operand(reader.index);
            let net = if old.get_type(self.ctx) == level.get_type(self.ctx) {
                level
            } else {
                *reset.get_or_insert_with(|| {
                    let reset = ToResetOp::new(self.ctx, level);
                    reset.get_operation().insert_before(self.ctx, self.end);
                    reset.result(self.ctx)
                })
            };
            Operation::replace_operand(reader.op, self.ctx, reader.index, net);
        }
    }
}
