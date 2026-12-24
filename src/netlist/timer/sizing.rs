//! Choosing how strong each cell is, and buffers for what no cell can drive.

use std::collections::{HashMap, HashSet};

use pliron::{context::Context, result::Result, value::Value};

use super::{Driver, NetState, Timer, TimerOptions};
use crate::{
    hw::ModuleOp,
    netlist::{CellDefOp, CellRefAttr, LibraryOp, LibraryTiming, fanout::split_nets},
};

/// Times that differ by less are the same.
const SAME: f64 = 1e-9;

/// What [`size_cells`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sizing {
    /// How many instances have another cell now.
    pub resized: usize,
    /// How many buffers were added.
    pub buffers: usize,
    /// The worst slack in ns, before and after.
    pub slack: [f64; 2],
    /// The area of the cells, before and after.
    pub area: [f64; 2],
    /// How many limits of the library are not kept, before and after.
    pub violations: [usize; 2],
}

/// Change the drive strengths of the cells of `module`, so that
///
/// 1. no cell drives more than it may, and no edge is slower than allowed. Where no
///    strength is enough, copies of the cell `buffer` share the readers;
/// 2. the slack is not negative, if that can be reached;
/// 3. the area is small, as far as 1 and 2 allow it.
///
/// A cell is only replaced by one with the same pins and the same function that the
/// library allows to use. Instances with `dont_touch` stay as they are. The slack may
/// become smaller, but not less than 0.
pub fn size_cells(
    ctx: &mut Context,
    module: &ModuleOp,
    library: &LibraryOp,
    timing: &LibraryTiming,
    options: TimerOptions,
    buffer: &str,
) -> Result<Sizing> {
    let mut timer = Timer::new(ctx, module, library, timing, options)?;
    let mut sizing = Sizing {
        slack: [timer.worst_slack(); 2],
        area: [timer.area(); 2],
        violations: [timer.violations().len(); 2],
        ..Sizing::default()
    };
    let mut sizes = Sizes::new(ctx, &mut timer)?;
    loop {
        let split = sizes.keep_limits(&mut timer);
        if split.is_empty() {
            break;
        }
        sizing.resized = sizing.resized.saturating_add(sizes.write(ctx, &timer));
        let buffers = split_nets(ctx, module, library, buffer, &split)?;
        if buffers == 0 {
            break;
        }
        sizing.buffers = sizing.buffers.saturating_add(buffers);
        timer = Timer::new(ctx, module, library, timing, options)?;
        sizes = Sizes::new(ctx, &mut timer)?;
    }
    sizes.speed_up(&mut timer);
    sizes.save_area(&mut timer);
    sizing.resized = sizing.resized.saturating_add(sizes.write(ctx, &timer));
    sizing.slack[1] = timer.worst_slack();
    sizing.area[1] = timer.area();
    sizing.violations[1] = timer.violations().len();
    Ok(sizing)
}

/// Whether an instance of one cell can become one of the other: they have the same
/// pins and compute the same.
fn exchangeable(ctx: &Context, a: &CellDefOp, b: &CellDefOp) -> bool {
    let pins = |def: &CellDefOp| def.pins(ctx).ok();
    let class = |def: &CellDefOp| def.class(ctx).ok();
    let tables = |def: &CellDefOp| def.truth_tables(ctx);
    pins(a).is_some()
        && pins(a) == pins(b)
        && class(a) == class(b)
        && a.flop(ctx) == b.flop(ctx)
        && tables(a).is_some()
        && tables(a) == tables(b)
}

/// The cells that each instance can have.
pub(super) struct Sizes {
    /// For each model of the timer, those that can replace it, the smallest first.
    of_model: HashMap<usize, Vec<usize>>,
    /// The model of each instance in the module.
    written: Vec<usize>,
    /// Instances that must stay as they are.
    fixed: Vec<bool>,
}

impl Sizes {
    pub fn new(ctx: &Context, timer: &mut Timer) -> Result<Self> {
        let library = timer.library.cells(ctx);
        let used: Vec<usize> = (0..timer.models.len()).collect();
        let mut of_model: HashMap<usize, Vec<usize>> = HashMap::new();
        for model in used {
            if of_model.contains_key(&model) {
                continue;
            }
            let Some(name) = timer.models.get(model).map(|m| m.cell.to_string()) else {
                continue;
            };
            let Some(def) = timer.library.cell(ctx, &name) else {
                continue;
            };
            let mut sizes = vec![];
            for other in &library {
                if other.is_dont_use(ctx) || !exchangeable(ctx, &def, other) {
                    continue;
                }
                sizes.extend(timer.model_of_cell(ctx, other)?);
            }
            let key = |m: &usize| timer.models.get(*m).map_or(0.0, |m| m.area);
            sizes.sort_by(|a, b| key(a).total_cmp(&key(b)).then(a.cmp(b)));
            // A cell that is not to be used is not in its own list.
            for size in sizes.iter().chain([&model]) {
                of_model.insert(*size, sizes.clone());
            }
        }
        let instances = timer.instances.iter();
        let fixed = instances.map(|i| i.op.is_dont_touch(ctx)).collect();
        Ok(Sizes {
            of_model,
            written: timer.instances.iter().map(|i| i.model).collect(),
            fixed,
        })
    }

    /// Put the cells that were chosen into the module. Returns how many are new.
    fn write(&mut self, ctx: &Context, timer: &Timer) -> usize {
        let mut count = 0_usize;
        for (instance, old) in timer.instances.iter().zip(&mut self.written) {
            if instance.model == *old {
                continue;
            }
            *old = instance.model;
            let model = timer.models.get(instance.model);
            if let (Some(model), Ok(cell)) = (model, instance.op.cell(ctx)) {
                let cell = CellRefAttr {
                    cell: model.cell.clone(),
                    ..cell
                };
                instance.op.set_attr_cell(ctx, cell);
                count = count.saturating_add(1);
            }
        }
        count
    }

    /// The other cells for an instance, the smallest first.
    pub fn of(&self, timer: &Timer, instance: usize) -> &[usize] {
        if self.fixed.get(instance).copied().unwrap_or(true) {
            return &[];
        }
        let model = timer.instances.get(instance).map(|i| i.model);
        let sizes = model.and_then(|m| self.of_model.get(&m));
        sizes.map_or(&[], Vec::as_slice)
    }

    /// Give each cell that breaks a limit the smallest strength that keeps it. Returns
    /// the nets for which there is none.
    fn keep_limits(&self, timer: &mut Timer) -> Vec<(Value, usize)> {
        // A stronger cell is more load for the one before it, so go from the outputs
        // back, and again if that was not enough.
        for _ in 0..8 {
            let mut changed = false;
            for instance in timer.in_order().into_iter().rev() {
                changed |= self.keep_limits_of(timer, instance);
            }
            if !changed {
                break;
            }
        }
        let broken = (0..timer.nets.len()).filter(|n| !timer.broken(*n).is_empty());
        let nets = broken.filter_map(|n| timer.nets.get(n));
        let readers = |n: &NetState| n.readers.len().saturating_add(n.ports);
        nets.map(|n| (n.net.0, readers(n))).collect()
    }

    /// Returns whether the instance has another cell.
    fn keep_limits_of(&self, timer: &mut Timer, instance: usize) -> bool {
        let is_kept = |timer: &Timer| {
            let outputs = timer.outputs_of(instance);
            outputs.into_iter().all(|n| timer.broken(n).is_empty())
        };
        if is_kept(timer) {
            return false;
        }
        let Some(old) = timer.instances.get(instance).map(|i| i.model) else {
            return false;
        };
        let area = |timer: &Timer, m: usize| timer.models.get(m).map_or(0.0, |m| m.area);
        let least = area(timer, old);
        for size in self.of(timer, instance).to_vec() {
            if size == old || area(timer, size) < least {
                continue;
            }
            timer.replace(instance, size);
            if is_kept(timer) {
                return true;
            }
        }
        timer.replace(instance, old);
        false
    }

    /// Make cells on the slowest path stronger or weaker until the slack is not
    /// negative, or nothing helps.
    fn speed_up(&self, timer: &mut Timer) {
        let mut useless: HashSet<(usize, usize)> = HashSet::new();
        let mut old = timer.slacks();
        while old.0 < 0.0 {
            let mut best: Option<(f64, usize, usize)> = None;
            for (instance, input, output) in timer.worst_path() {
                let Some(now) = timer.instances.get(instance).map(|i| i.model) else {
                    continue;
                };
                for size in self.of(timer, instance).to_vec() {
                    if size == now || useless.contains(&(instance, size)) {
                        continue;
                    }
                    let gain = timer.gain(instance, size, input, output);
                    if gain > SAME && best.is_none_or(|(most, ..)| gain > most) {
                        best = Some((gain, instance, size));
                    }
                }
            }
            let Some((_, instance, size)) = best else {
                break;
            };
            if !self.is_better(timer, instance, size, |new| {
                // The slowest path must not get slower. If others are as slow, it is
                // enough that the sum gets better.
                new.0 > old.0 + SAME || (new.0 >= old.0 - SAME && new.1 > old.1 + SAME)
            }) {
                useless.insert((instance, size));
                continue;
            }
            // What did not help before can help now.
            let new = timer.slacks();
            if new.0 > old.0 + SAME {
                useless.clear();
            }
            old = new;
        }
    }

    /// Make cells smaller where no path gets late by it.
    fn save_area(&self, timer: &mut Timer) {
        for _ in 0..4 {
            let mut changed = false;
            for instance in timer.in_order().into_iter().rev() {
                let Some(now) = timer.instances.get(instance).map(|i| i.model) else {
                    continue;
                };
                let old = timer.slacks();
                for size in self.of(timer, instance).to_vec() {
                    let area = |m: usize| timer.models.get(m).map_or(0.0, |m| m.area);
                    if area(size) >= area(now) {
                        break;
                    }
                    let is_enough =
                        |new: (f64, f64)| new.0 >= old.0.min(0.0) - SAME && new.1 >= old.1 - SAME;
                    if self.is_better(timer, instance, size, is_enough) {
                        changed = true;
                        break;
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Use the cell `size`, but only if it breaks no limit and `good` says that the
    /// slacks are.
    fn is_better(
        &self,
        timer: &mut Timer,
        instance: usize,
        size: usize,
        good: impl Fn((f64, f64)) -> bool,
    ) -> bool {
        let Some(old) = timer.instances.get(instance).map(|i| i.model) else {
            return false;
        };
        let mut changed = timer.replace(instance, size);
        // An input that got slower can also break the limit of the new cell.
        let inputs = timer.instances.get(instance).map(|i| i.inputs.clone());
        changed.extend(inputs.unwrap_or_default());
        let is_kept = changed.iter().all(|n| timer.broken(*n).is_empty());
        if is_kept && good(timer.slacks()) {
            return true;
        }
        timer.replace(instance, old);
        false
    }
}

impl Timer<'_> {
    fn area(&self) -> f64 {
        let models = self
            .instances
            .iter()
            .filter_map(|i| self.models.get(i.model));
        models.map(|m| m.area).sum()
    }

    /// The instances of the slowest path from its end, each with the numbers of the
    /// nets by which the path comes in and goes out. The first cell of a path that
    /// starts at a flop has no net by which it comes in.
    fn worst_path(&self) -> Vec<(usize, Option<usize>, usize)> {
        let slack = |net: &&usize| self.end_slack(**net);
        let end = self
            .ends
            .iter()
            .min_by(|a, b| slack(a).total_cmp(&slack(b)));
        let Some(end) = end.copied() else {
            return vec![];
        };
        let required = self.required_at_end(end);
        let arrival = self.nets.get(end).map_or(super::NEVER, |n| n.arrival);
        let rises = required[0] - arrival[0] <= required[1] - arrival[1];
        let mut at = Some((end, usize::from(!rises)));
        let mut path = vec![];
        while let Some((net, edge)) = at {
            let Some(Driver::Cell(instance, _)) = self.nets.get(net).map(|n| n.driver) else {
                break;
            };
            at = self.cause(net, edge);
            path.push((instance, at.map(|(net, _)| net), net));
        }
        path
    }

    /// The net and the edge that cause the latest arrival of an edge.
    fn cause(&self, net: usize, edge: usize) -> Option<(usize, usize)> {
        let state = self.nets.get(net)?;
        let Driver::Cell(number, output) = state.driver else {
            return None;
        };
        let instance = self.instances.get(number)?;
        let mut latest: Option<(f64, (usize, usize))> = None;
        for arc in &self.model_of(number)?.outputs.get(output)?.arcs {
            let from = self.at_input(instance, arc.from);
            for (start, ends) in Self::through(arc, from, state.load).iter().enumerate() {
                if let Some((time, _)) = ends.get(edge).copied().flatten()
                    && latest.is_none_or(|(old, _)| time > old)
                {
                    latest = Some((time, (*instance.inputs.get(arc.from)?, start)));
                }
            }
        }
        latest.map(|(_, at)| at)
    }

    /// About how much earlier `output` is with another cell for the instance, as far as
    /// that cell and the one that drives `input` make a difference.
    fn gain(&mut self, instance: usize, size: usize, input: Option<usize>, output: usize) -> f64 {
        let latest = |timer: &Self| {
            let arrival = timer.nets.get(output).map_or(super::NEVER, |n| n.arrival);
            arrival[0].max(arrival[1])
        };
        let before = latest(self);
        let Some(old) = self.instances.get(instance).map(|i| i.model) else {
            return 0.0;
        };
        let nets: Vec<usize> = input.into_iter().chain([output]).collect();
        let saved: Vec<(usize, NetState)> = nets
            .iter()
            .filter_map(|n| Some((*n, self.nets.get(*n)?.clone())))
            .collect();
        if let Some(instance) = self.instances.get_mut(instance) {
            instance.model = size;
        }
        if let Some(input) = input {
            self.find_load(input);
        }
        for net in nets {
            self.update(net);
        }
        let after = latest(self);
        if let Some(instance) = self.instances.get_mut(instance) {
            instance.model = old;
        }
        for (net, state) in saved {
            if let Some(net) = self.nets.get_mut(net) {
                *net = state;
            }
        }
        before - after
    }
}
