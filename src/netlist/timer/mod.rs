//! Static timing analysis of a mapped netlist (`docs/netlist_dialect.md`, "Timing").
//!
//! It finds the latest arrival at every net, with the delays of the cells for the slew and
//! the load that they really have, but without the resistance of wires.

mod model;
mod sizing;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};

use pliron::{
    builtin::op_interfaces::SymbolOpInterface, context::Context, linked_list::ContainsLinkedList,
    op::Op, operation::Operation, result::Result, r#type::Typed, value::Value, verify_err,
    verify_error,
};

use super::{
    CellDefOp, CellOp, LibraryOp, LibraryTiming, Sense,
    attributes::PinKind,
    nets::{Net, nets},
};
pub use sizing::{Sizing, size_cells};

use crate::{
    hw::{ModuleOp, OutputOp},
    seq::ClockType,
};
use model::{Arc, Model};

/// Something for a rising and for a falling edge.
type Edges = [f64; 2];

const NEVER: Edges = [f64::NEG_INFINITY; 2];
const ALWAYS: Edges = [f64::INFINITY; 2];

/// What is outside of the netlist. Times are in ns, and capacitances in pF.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimerOptions {
    /// The period of the only clock. Its edges are at every flop and every clock gate at the
    /// same time, also behind a clock gate.
    pub period: f64,
    pub clock_slew: f64,
    /// When the inputs of the module have their value, after the edge of the clock.
    pub input_delay: f64,
    pub input_slew: f64,
    /// How long before the next edge the outputs must have their value.
    pub output_delay: f64,
    /// The load at each output of the module.
    pub output_load: f64,
    /// The load of the wire to each reader of a net. An estimate, as nothing is placed.
    pub wire_load: f64,
}

/// A net with a load, a slew or both above what the library allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Violation {
    /// The output of a cell drives more than it may.
    Capacitance,
    /// An edge is too slow, where a cell drives the net or where one reads it.
    Transition,
}

/// Where a net comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Driver {
    /// A port of the module, or an instance of another module.
    Outside,
    /// A constant, which has no edges.
    Never,
    /// An instance, and the number of its output.
    Cell(usize, usize),
}

#[derive(Clone, Debug)]
struct NetState {
    net: Net,
    driver: Driver,
    /// Instances, with the number of the input.
    readers: Vec<(usize, usize)>,
    /// How many outputs of the module it is.
    ports: usize,
    /// A clock is not timed: its tree is built during place and route.
    is_clock: bool,
    load: Edges,
    arrival: Edges,
    slew: Edges,
    required: Edges,
}

struct Instance {
    op: CellOp,
    model: usize,
    inputs: Vec<usize>,
    outputs: Vec<usize>,
    /// Which input is a clock.
    clock: Option<usize>,
    /// It is higher than that of every instance that it gets a value from.
    level: usize,
}

/// The timing of a module in [`NetlistForm::Mapped`](super::NetlistForm::Mapped).
pub struct Timer<'t> {
    options: TimerOptions,
    timing: &'t LibraryTiming,
    library: LibraryOp,
    models: Vec<Model<'t>>,
    /// The number of the model of each cell that was used.
    known: HashMap<String, usize>,
    nets: Vec<NetState>,
    instances: Vec<Instance>,
    index: HashMap<Net, usize>,
    /// The nets where paths end: at a port, or at a flop.
    ends: Vec<usize>,
}

impl<'t> Timer<'t> {
    /// Find the timing of `module`, whose cells are all of `library`. `timing` is that of
    /// the library in one corner.
    pub fn new(
        ctx: &Context,
        module: &ModuleOp,
        library: &LibraryOp,
        timing: &'t LibraryTiming,
        options: TimerOptions,
    ) -> Result<Self> {
        let mut timer = Timer {
            options,
            timing,
            library: *library,
            models: vec![],
            known: HashMap::new(),
            nets: vec![],
            instances: vec![],
            index: HashMap::new(),
            ends: vec![],
        };
        timer.read(ctx, module)?;
        timer.find_levels(ctx, module)?;
        for net in 0..timer.nets.len() {
            timer.find_load(net);
        }
        let is_end =
            |net: &NetState| net.ports > 0 || net.readers.iter().any(|(i, _)| timer.is_clocked(*i));
        let nets = timer.nets.iter().enumerate();
        timer.ends = nets.filter(|(_, n)| is_end(n)).map(|(i, _)| i).collect();
        timer.update_all();
        timer.require();
        Ok(timer)
    }

    fn net(&mut self, net: Net, driver: Driver) -> usize {
        let next = self.nets.len();
        let number = *self.index.entry(net).or_insert(next);
        if number == next {
            self.nets.push(NetState {
                net,
                driver,
                readers: vec![],
                ports: 0,
                is_clock: false,
                load: [0.0; 2],
                arrival: NEVER,
                slew: [0.0; 2],
                required: ALWAYS,
            });
        } else if driver != Driver::Outside
            && let Some(state) = self.nets.get_mut(number)
        {
            state.driver = driver;
        }
        number
    }

    fn read(&mut self, ctx: &Context, module: &ModuleOp) -> Result<()> {
        let body = module.get_body(ctx);
        for op in body.deref(ctx).iter(ctx) {
            if let Some(cell) = Operation::get_op::<CellOp>(op, ctx) {
                self.read_cell(ctx, cell)?;
            } else if Operation::is_op::<super::TieOp>(op, ctx) {
                for result in op.deref(ctx).results() {
                    self.net((result, 0), Driver::Never);
                }
            } else if Operation::is_op::<OutputOp>(op, ctx) {
                for value in op.deref(ctx).operands() {
                    for net in nets(ctx, value)? {
                        let net = self.net(net, Driver::Outside);
                        if let Some(state) = self.nets.get_mut(net) {
                            state.ports = state.ports.saturating_add(1);
                        }
                    }
                }
            }
        }
        let clock = ClockType::get(ctx).into();
        for state in &mut self.nets {
            state.is_clock = state.net.0.get_type(ctx) == clock;
        }
        Ok(())
    }

    fn read_cell(&mut self, ctx: &Context, op: CellOp) -> Result<()> {
        let name = op.cell(ctx)?.cell.to_string();
        let model = self.model(ctx, &name).ok_or_else(|| {
            verify_error!(op.loc(ctx), "there is no timing for a cell named {}", name)
        })??;
        let def = self.library.cell(ctx, &name);
        let pins = def.map(|def| def.inputs(ctx)).transpose()?;
        let clock = pins.and_then(|pins| pins.iter().position(|p| p.kind == PinKind::Clock));
        let number = self.instances.len();
        let mut inputs = vec![];
        let operands: Vec<Value> = op.get_operation().deref(ctx).operands().collect();
        for (pin, value) in operands.into_iter().enumerate() {
            let Some(net) = nets(ctx, value)?.first().copied() else {
                return verify_err!(op.loc(ctx), "input {} has no net", pin);
            };
            let net = self.net(net, Driver::Outside);
            if let Some(state) = self.nets.get_mut(net) {
                state.readers.push((number, pin));
            }
            inputs.push(net);
        }
        let mut outputs = vec![];
        for (pin, value) in op.results(ctx).into_iter().enumerate() {
            outputs.push(self.net((value, 0), Driver::Cell(number, pin)));
        }
        self.instances.push(Instance {
            op,
            model,
            inputs,
            outputs,
            clock,
            level: 0,
        });
        Ok(())
    }

    /// The number of the model of a cell. `None` if the library does not have the cell.
    fn model(&mut self, ctx: &Context, name: &str) -> Option<Result<usize>> {
        if let Some(known) = self.known.get(name) {
            return Some(Ok(*known));
        }
        let def = self.library.cell(ctx, name)?;
        let model = match Model::new(ctx, &def, self.timing) {
            Ok(model) => model,
            Err(e) => return Some(Err(e)),
        };
        let number = self.models.len();
        self.models.push(model);
        self.known.insert(name.to_string(), number);
        Some(Ok(number))
    }

    /// Like [`model`](Self::model), for a cell whose definition is known. `None` if there is
    /// no timing for it.
    fn model_of_cell(&mut self, ctx: &Context, def: &CellDefOp) -> Result<Option<usize>> {
        let name = def.get_symbol_name(ctx).to_string();
        if !self.timing.cells.contains_key(&name) {
            return Ok(None);
        }
        self.model(ctx, &name).transpose()
    }

    /// The instances that a change of an instance can reach at once.
    fn readers_of(&self, instance: usize) -> impl Iterator<Item = usize> + '_ {
        let outputs = self.instances.get(instance).into_iter();
        let nets = outputs
            .flat_map(|i| &i.outputs)
            .filter_map(|n| self.nets.get(*n));
        nets.flat_map(|n| &n.readers).map(|(reader, _)| *reader)
    }

    /// Whether an instance starts new paths.
    fn is_clocked(&self, instance: usize) -> bool {
        self.instances
            .get(instance)
            .is_some_and(|i| i.clock.is_some())
    }

    fn find_levels(&mut self, ctx: &Context, module: &ModuleOp) -> Result<()> {
        let mut waits: Vec<usize> = vec![0; self.instances.len()];
        for from in 0..self.instances.len() {
            let readers: Vec<usize> = self.readers_of(from).collect();
            for to in readers {
                if let Some(waits) = waits.get_mut(to)
                    && !self.is_clocked(from)
                {
                    *waits = waits.saturating_add(1);
                }
            }
        }
        let is_free = |(i, waits): (usize, &usize)| (*waits == 0).then_some(i);
        let mut ready: Vec<usize> = waits.iter().enumerate().filter_map(is_free).collect();
        let mut done = 0_usize;
        while let Some(from) = ready.pop() {
            done = done.saturating_add(1);
            if self.is_clocked(from) {
                continue;
            }
            let level = self
                .instances
                .get(from)
                .map_or(0, |i| i.level)
                .saturating_add(1);
            let readers: Vec<usize> = self.readers_of(from).collect();
            for to in readers {
                if let Some(instance) = self.instances.get_mut(to) {
                    instance.level = instance.level.max(level);
                }
                if let Some(waits) = waits.get_mut(to) {
                    *waits = waits.saturating_sub(1);
                    if *waits == 0 {
                        ready.push(to);
                    }
                }
            }
        }
        if done < self.instances.len() {
            return verify_err!(
                module.loc(ctx),
                "a loop of cells without a flop has no timing"
            );
        }
        Ok(())
    }

    fn model_of(&self, instance: usize) -> Option<&Model<'t>> {
        let instance = self.instances.get(instance)?;
        self.models.get(instance.model)
    }

    fn find_load(&mut self, net: usize) {
        let Some(state) = self.nets.get(net) else {
            return;
        };
        let ports = state.ports as f64;
        let wires = (state.readers.len() as f64 + ports) * self.options.wire_load;
        let mut load = [ports * self.options.output_load + wires; 2];
        for (reader, pin) in &state.readers {
            let input = self.model_of(*reader).and_then(|m| m.inputs.get(*pin));
            if let Some(input) = input {
                load = [
                    load[0] + input.capacitance[0],
                    load[1] + input.capacitance[1],
                ];
            }
        }
        if let Some(state) = self.nets.get_mut(net) {
            state.load = load;
        }
    }

    /// The edges at the end of an arc, for each edge at its start: the arrival and the
    /// slew.
    fn through(arc: &Arc, from: (Edges, Edges), load: Edges) -> [[Option<(f64, f64)>; 2]; 2] {
        let (arrival, slew) = from;
        let causes = |from: usize, to: usize| match arc.sense {
            Some(Sense::Positive) => from == to,
            Some(Sense::Negative) => from != to,
            Some(Sense::Both) | None => true,
        };
        [0, 1].map(|from: usize| {
            [0, 1].map(|to: usize| {
                let table = arc.tables.get(to).copied().flatten()?;
                let (arrival, slew) = (arrival.get(from)?, slew.get(from)?);
                let load = load.get(to)?;
                if !causes(from, to) || !arrival.is_finite() {
                    return None;
                }
                let delay = table.delay.value(*slew, *load);
                Some((arrival + delay, table.transition.value(*slew, *load)))
            })
        })
    }

    /// The arrival and the slew at an input of an instance.
    fn at_input(&self, instance: &Instance, pin: usize) -> (Edges, Edges) {
        let net = instance.inputs.get(pin).and_then(|n| self.nets.get(*n));
        net.map_or((NEVER, [0.0; 2]), |n| (n.arrival, n.slew))
    }

    /// The arrival and the slew at a net.
    fn evaluate(&self, net: &NetState) -> (Edges, Edges) {
        if net.is_clock {
            return (NEVER, [self.options.clock_slew; 2]);
        }
        let (instance, output) = match net.driver {
            Driver::Outside => {
                let options = &self.options;
                return ([options.input_delay; 2], [options.input_slew; 2]);
            }
            Driver::Never => return (NEVER, [0.0; 2]),
            Driver::Cell(instance, output) => (instance, output),
        };
        let (mut arrival, mut slew) = (NEVER, [0.0; 2]);
        let output = self.model_of(instance).and_then(|m| m.outputs.get(output));
        let (Some(output), Some(instance)) = (output, self.instances.get(instance)) else {
            return (arrival, slew);
        };
        // The clock rises at 0.
        let clock = ([0.0, f64::NEG_INFINITY], [self.options.clock_slew; 2]);
        let clocked = output.clocked.iter().map(|arc| (arc, clock));
        let arcs = output.arcs.iter();
        let arcs = arcs.map(|arc| (arc, self.at_input(instance, arc.from)));
        for (arc, from) in clocked.chain(arcs) {
            let ends = if output.clocked.is_empty() {
                Self::through(arc, from, net.load)
            } else {
                // The sense says nothing here: one edge of the clock causes both.
                let any = Arc {
                    sense: None,
                    ..arc.clone()
                };
                Self::through(&any, from, net.load)
            };
            for ends in ends {
                for ((arrival, slew), end) in arrival.iter_mut().zip(&mut slew).zip(ends) {
                    if let Some((a, s)) = end {
                        *arrival = arrival.max(a);
                        *slew = slew.max(s);
                    }
                }
            }
        }
        (arrival, slew)
    }

    /// Update one net. Returns whether it changed.
    fn update(&mut self, net: usize) -> bool {
        let Some(state) = self.nets.get(net) else {
            return false;
        };
        let (arrival, slew) = self.evaluate(state);
        let changed = state.arrival != arrival || state.slew != slew;
        if let Some(state) = self.nets.get_mut(net) {
            (state.arrival, state.slew) = (arrival, slew);
        }
        changed
    }

    /// The instances, those that others read from first.
    fn in_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.instances.len()).collect();
        let key = |i: &usize| {
            let level = self.instances.get(*i).map_or(0, |i| i.level);
            // The output of a flop does not wait for its input.
            (!self.is_clocked(*i), level)
        };
        order.sort_by_key(key);
        order
    }

    fn outputs_of(&self, instance: usize) -> Vec<usize> {
        let instance = self.instances.get(instance);
        instance.map_or(vec![], |i| i.outputs.clone())
    }

    fn update_all(&mut self) {
        for net in 0..self.nets.len() {
            let driver = self.nets.get(net).map(|n| n.driver);
            if !matches!(driver, Some(Driver::Cell(..))) {
                self.update(net);
            }
        }
        for instance in self.in_order() {
            for net in self.outputs_of(instance) {
                self.update(net);
            }
        }
    }

    /// The setup time at an input, for both edges. `None` if it has none.
    fn setup(&self, instance: usize, pin: usize) -> Option<Edges> {
        let input = self.model_of(instance)?.inputs.get(pin)?;
        let (_, slew) = self.at_input(self.instances.get(instance)?, pin);
        let clock = self.options.clock_slew;
        let mut setup: Option<Edges> = None;
        for [rise, fall] in &input.setup {
            let new = [
                (*rise)?.value(clock, slew[0]),
                (*fall)?.value(clock, slew[1]),
            ];
            let old = setup.unwrap_or(new);
            setup = Some([old[0].max(new[0]), old[1].max(new[1])]);
        }
        setup
    }

    /// When a net must have its value for the ports and flops that read it.
    fn required_at_end(&self, net: usize) -> Edges {
        let end = self.options.period;
        let Some(state) = self.nets.get(net) else {
            return ALWAYS;
        };
        let mut required = ALWAYS;
        if state.ports > 0 {
            required = [end - self.options.output_delay; 2];
        }
        for (reader, pin) in &state.readers {
            if let Some(setup) = self.setup(*reader, *pin) {
                required = [
                    required[0].min(end - setup[0]),
                    required[1].min(end - setup[1]),
                ];
            }
        }
        required
    }

    /// Find when each net must have its value.
    pub fn require(&mut self) {
        for net in 0..self.nets.len() {
            let required = self.required_at_end(net);
            if let Some(state) = self.nets.get_mut(net) {
                state.required = required;
            }
        }
        for number in self.in_order().into_iter().rev() {
            let Some(instance) = self.instances.get(number) else {
                continue;
            };
            let mut found: Vec<(usize, Edges)> = vec![];
            let outputs = self.model_of(number).map_or(&[][..], |m| &m.outputs);
            for (output, net) in outputs.iter().zip(&instance.outputs) {
                let Some(net) = self.nets.get(*net) else {
                    continue;
                };
                for arc in &output.arcs {
                    let from = self.at_input(instance, arc.from);
                    let ends = Self::through(arc, from, net.load);
                    let mut required = ALWAYS;
                    for ((required, arrival), ends) in required.iter_mut().zip(from.0).zip(ends) {
                        for (end, limit) in ends.into_iter().zip(net.required) {
                            if let Some((end, _)) = end {
                                *required = required.min(limit - (end - arrival));
                            }
                        }
                    }
                    if let Some(input) = instance.inputs.get(arc.from) {
                        found.push((*input, required));
                    }
                }
            }
            for (net, required) in found {
                if let Some(state) = self.nets.get_mut(net) {
                    let [rise, fall] = state.required;
                    state.required = [rise.min(required[0]), fall.min(required[1])];
                }
            }
        }
    }

    /// Use another cell for an instance, and update the arrivals that this changes.
    /// Returns the nets whose load or edges may be others now. The required times stay as they
    /// were until [`require`](Self::require).
    fn replace(&mut self, instance: usize, model: usize) -> Vec<usize> {
        let Some(state) = self.instances.get_mut(instance) else {
            return vec![];
        };
        state.model = model;
        let inputs = state.inputs.clone();
        // By level, so that each instance is updated once.
        let mut waiting: BTreeSet<(usize, usize)> = BTreeSet::new();
        let level = |timer: &Self, i: usize| {
            let level = timer.instances.get(i).map_or(0, |i| i.level);
            if timer.is_clocked(i) {
                0
            } else {
                level.saturating_add(1)
            }
        };
        waiting.insert((level(self, instance), instance));
        for net in inputs {
            self.find_load(net);
            if let Some(Driver::Cell(driver, _)) = self.nets.get(net).map(|n| n.driver) {
                waiting.insert((level(self, driver), driver));
            }
        }
        let mut changed = vec![];
        while let Some((_, instance)) = waiting.pop_first() {
            for net in self.outputs_of(instance) {
                changed.push(net);
                if !self.update(net) {
                    continue;
                }
                let readers = self.nets.get(net).map_or(&[][..], |n| &n.readers);
                let readers = readers.iter().filter(|(i, _)| !self.is_clocked(*i));
                waiting.extend(readers.map(|(i, _)| (level(self, *i), *i)));
            }
        }
        changed
    }

    /// The latest arrival at the output `pin` of each instance, for a rising and for a
    /// falling edge, in ns. Minus infinity for an edge that never comes.
    pub fn arrivals(&self) -> impl Iterator<Item = (CellOp, usize, [f64; 2])> + '_ {
        self.at_outputs(|net| net.arrival)
    }

    /// The largest slew there.
    pub fn slews(&self) -> impl Iterator<Item = (CellOp, usize, [f64; 2])> + '_ {
        self.at_outputs(|net| net.slew)
    }

    fn at_outputs(
        &self,
        value: impl Fn(&NetState) -> Edges + 'static,
    ) -> impl Iterator<Item = (CellOp, usize, Edges)> + '_ {
        let outputs = self.instances.iter().flat_map(|i| {
            let outputs = i.outputs.iter().enumerate();
            outputs.map(|(pin, net)| (i.op, pin, *net))
        });
        outputs.filter_map(move |(op, pin, net)| Some((op, pin, value(self.nets.get(net)?))))
    }

    /// The least time that is left on any path, in ns. Negative if the module is too slow
    /// for the clock.
    pub fn worst_slack(&self) -> f64 {
        self.slacks().0
    }

    /// The least time that is left, and the sum over all ends of paths that are late.
    fn slacks(&self) -> (f64, f64) {
        let mut worst = f64::INFINITY;
        let mut total = 0.0;
        for end in &self.ends {
            let slack = self.end_slack(*end);
            worst = worst.min(slack);
            total += slack.min(0.0);
        }
        (worst, total)
    }

    fn end_slack(&self, end: usize) -> f64 {
        let required = self.required_at_end(end);
        let arrival = self.nets.get(end).map_or(NEVER, |n| n.arrival);
        (required[0] - arrival[0]).min(required[1] - arrival[1])
    }

    /// The limits of the library that the netlist does not keep, with the instance that
    /// drives the net.
    pub fn violations(&self) -> Vec<(CellOp, Violation)> {
        let mut found = vec![];
        for net in 0..self.nets.len() {
            let Some(Driver::Cell(instance, _)) = self.nets.get(net).map(|n| n.driver) else {
                continue;
            };
            if let Some(instance) = self.instances.get(instance) {
                found.extend(self.broken(net).into_iter().map(|v| (instance.op, v)));
            }
        }
        found
    }

    /// The limits that a net does not keep. One that no cell drives keeps all, and so does
    /// a clock, whose buffers come with its tree.
    fn broken(&self, net: usize) -> Vec<Violation> {
        let mut found = vec![];
        let Some(net) = self.nets.get(net) else {
            return found;
        };
        let Driver::Cell(instance, output) = net.driver else {
            return found;
        };
        if net.is_clock {
            return found;
        }
        let model = self.model_of(instance).and_then(|m| m.outputs.get(output));
        let Some(output) = model else {
            return found;
        };
        let more = |edges: Edges, limit: f64| edges[0].max(edges[1]) > limit;
        if more(net.load, output.max_capacitance) {
            found.push(Violation::Capacitance);
        }
        let limits = net.readers.iter().filter_map(|(reader, pin)| {
            let input = self.model_of(*reader)?.inputs.get(*pin)?;
            Some(input.max_transition)
        });
        if more(net.slew, limits.fold(output.max_transition, f64::min)) {
            found.push(Violation::Transition);
        }
        found
    }
}
