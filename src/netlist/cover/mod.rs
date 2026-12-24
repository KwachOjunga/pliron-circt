//! Choosing cells for a graph, for the least area or the least delay
//! (`docs/netlist_dialect.md`, "The cover").
//!
//! See Mishchenko, Chatterjee, Brayton, "Improvements to technology mapping for
//! LUT-based FPGAs" (IEEE TCAD 2007), for area flow and exact area.

mod map;
mod patterns;
#[cfg(test)]
mod tests;
mod timing;

use std::collections::HashMap;

use thiserror::Error;

use super::gate_set::{GateSet, LibraryGate};
use crate::synth::{Aig, AigLit, AigView, AigerError, Cut, CutLimits, CutSets, MAX_CUT_LEAVES};
pub use map::{DelayGoal, RegisterDelays, map_for_area, map_for_delay};
use patterns::{Pattern, Patterns};
use timing::{ALWAYS, Edges, NEVER, PinDelay, back, latest, through};
pub use timing::{CoverTiming, GateDelays};

/// Why a graph could not be mapped.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum CoverError {
    #[error("the library has no inverter")]
    NoInverter,
    #[error("the library has no cell for variable {0}, not even for the AND of two inputs")]
    NoCell(u32),
    #[error("there are no delays for cell {0}")]
    NoTiming(String),
    #[error(transparent)]
    Graph(#[from] AigerError),
}

/// How much work to do for a small area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoverEffort {
    pub cuts: CutLimits,
    /// How often to choose by area flow, after the first time.
    pub flow_rounds: usize,
    /// How often to choose by exact area.
    pub exact_rounds: usize,
}

impl Default for CoverEffort {
    fn default() -> Self {
        CoverEffort {
            cuts: CutLimits {
                leaves: 6,
                cuts: 16,
                redundant: true,
            },
            flow_rounds: 2,
            exact_rounds: 3,
        }
    }
}

/// A cell of a [`Cover`]. A literal stands for a net: the value of a node, or the
/// inverse of it, which is a net of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverCell<'a> {
    pub gate: &'a LibraryGate,
    /// What drives each of [`LibraryGate::inputs`].
    pub inputs: Vec<AigLit>,
    pub output: AigLit,
}

/// Cells that compute the outputs of a graph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cover<'a> {
    /// Each cell comes after those it reads.
    pub cells: Vec<CoverCell<'a>>,
    /// The net of each output. It can also be an input or a constant.
    pub outputs: Vec<AigLit>,
    /// With a [`CoverTiming`]: when the last output has its value, in ns, by its delays.
    pub delay: Option<f64>,
}

impl<'a> Cover<'a> {
    /// Cover `aig` with the gates of `set`, for the least area.
    ///
    /// Delay and drive strength have no influence. The cost is the area of the cells,
    /// with inverters. A constant costs nothing.
    pub fn new(aig: &Aig, set: &'a GateSet, effort: CoverEffort) -> Result<Self, CoverError> {
        Self::find(aig, set, effort, None)
    }

    /// Cover `aig` with the gates of `set`, for the least delay, or for a target. Where
    /// there is time left, cells with a smaller area are taken.
    pub fn with_timing(
        aig: &Aig,
        set: &'a GateSet,
        effort: CoverEffort,
        timing: &CoverTiming<'_>,
    ) -> Result<Self, CoverError> {
        Self::find(aig, set, effort, Some(timing))
    }

    fn find(
        aig: &Aig,
        set: &'a GateSet,
        effort: CoverEffort,
        timing: Option<&CoverTiming<'_>>,
    ) -> Result<Self, CoverError> {
        let view = AigView::new(aig)?;
        let patterns = Patterns::new(set).ok_or(CoverError::NoInverter)?;
        let mut mapper = Mapper::new(&view, &patterns, timing);
        mapper.find_sites(effort.cuts)?;
        mapper.count_readers();
        mapper.set_target();
        for _ in 0..effort.flow_rounds {
            mapper.update_shares();
            mapper.require();
            mapper.flow_round();
            mapper.count_readers();
        }
        for _ in 0..effort.exact_rounds {
            mapper.require();
            mapper.exact_round();
        }
        Ok(mapper.cover())
    }

    /// The area of all cells.
    pub fn area(&self) -> f64 {
        self.cells.iter().map(|c| c.gate.area).sum()
    }
}

/// What drives a net.
#[derive(Clone, Copy, Debug)]
enum Choice {
    /// Nothing is needed: an input or a constant.
    Given,
    /// This net is the same as another one.
    Same(AigLit),
    /// An inverter, from the other polarity.
    Invert,
    /// A gate that reads leaves of a site.
    Gate { site: u32, pattern: Pattern },
}

/// Where cells can go: a cut whose function has patterns.
#[derive(Clone, Copy, Debug)]
struct Site {
    leaves: [u32; MAX_CUT_LEAVES],
    /// The lists of patterns for the node and for its inverse.
    lists: [Option<u32>; 2],
}

/// What a cut is good for.
enum Use {
    Same(AigLit),
    Site(Site),
}

/// What is known about the function of a cut, whatever the leaves are.
#[derive(Clone, Copy)]
enum Known {
    /// It is the same as this leaf, or a constant, or the inverse of that.
    Same(Option<usize>, bool),
    /// There are patterns, for these leaves.
    Cells {
        lists: [Option<u32>; 2],
        places: [Option<usize>; MAX_CUT_LEAVES],
    },
}

/// Cuts that are good for delay and cuts that are good for area, in turn, so that some of
/// both stay. The input has the cost for each.
fn both_kinds(cuts: &mut Vec<(f64, f64, Cut, Option<Use>)>) -> Vec<(f64, Cut, Option<Use>)> {
    cuts.sort_by(|a, b| {
        let size = a.2.leaves().len().cmp(&b.2.leaves().len());
        let same = size.then_with(|| a.2.leaves().cmp(b.2.leaves()));
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.total_cmp(&b.1))
            .then(same)
    });
    let mut by_area: Vec<usize> = (0..cuts.len()).collect();
    let area = |i: &usize| cuts.get(*i).map_or(f64::INFINITY, |c| c.1);
    by_area.sort_by(|a, b| area(a).total_cmp(&area(b)));
    let mut waiting: Vec<_> = cuts.drain(..).map(Some).collect();
    let mut ranked = Vec::with_capacity(waiting.len());
    for (i, j) in by_area.into_iter().enumerate() {
        for place in [i, j] {
            if let Some((_, cost, cut, found)) = waiting.get_mut(place).and_then(Option::take) {
                ranked.push((cost, cut, found));
            }
        }
    }
    ranked
}

struct Mapper<'v, 'p, 'a> {
    view: &'v AigView,
    patterns: &'p Patterns<'a>,
    /// By the number of leaves and the word of the function.
    known: HashMap<(usize, u64), Option<Known>>,
    sites: Vec<Site>,
    /// Where the sites of each variable end.
    ends: Vec<usize>,
    // What follows is by the code of a literal.
    choices: Vec<Choice>,
    /// How many cells and outputs of the cover read a net. 0 if it is not needed.
    readers: Vec<u32>,
    /// How many readers to expect. They share the area.
    shares: Vec<f64>,
    /// The area of a net and all that is behind it, for each reader.
    flow: Vec<f64>,
    /// When a net has its value. All 0 if delay does not count.
    arrivals: Vec<Edges>,
    /// When a net must have its value. Any time is right for one that is not needed.
    required: Vec<Edges>,
    timing: Option<Times>,
}

/// The delays, by the numbers of the gates in [`Patterns`].
struct Times {
    gates: Vec<Vec<PinDelay>>,
    inverter: PinDelay,
    /// For each output of the graph.
    margins: Vec<f64>,
    target: Option<f64>,
}

/// One way to drive a net.
#[derive(Clone, Copy, Debug)]
struct Driver {
    /// An area.
    cost: f64,
    arrival: Edges,
    choice: Choice,
}

/// No way to drive a net.
const NONE: Driver = Driver {
    cost: f64::INFINITY,
    arrival: ALWAYS,
    choice: Choice::Invert,
};

/// What makes an option the best one, if both are in time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aim {
    Delay,
    Area,
}

fn in_time(arrival: Edges, required: Edges) -> bool {
    let mut both = arrival.iter().zip(&required);
    both.all(|(a, r)| *a <= *r + 1e-9)
}

/// Whether `new` is a better driver than `old` for a net with this required time.
fn better(aim: Aim, new: &Driver, old: &Driver, required: Edges) -> bool {
    let earlier = less(latest(new.arrival), latest(old.arrival));
    match (
        in_time(new.arrival, required),
        in_time(old.arrival, required),
    ) {
        (true, false) => true,
        (false, true) => false,
        (false, false) => earlier,
        (true, true) if aim == Aim::Area => {
            less(new.cost, old.cost) || (earlier && !less(old.cost, new.cost))
        }
        (true, true) => {
            let later = less(latest(old.arrival), latest(new.arrival));
            earlier || (!later && less(new.cost, old.cost))
        }
    }
}

/// The first of two costs must be lower by more than a rounding error.
fn less(a: f64, b: f64) -> bool {
    a < b - 1e-6
}

fn get<T: Copy + Default>(list: &[T], lit: AigLit) -> T {
    list.get(lit.code() as usize).copied().unwrap_or_default()
}

fn set<T>(list: &mut [T], lit: AigLit, value: T) {
    if let Some(place) = list.get_mut(lit.code() as usize) {
        *place = value;
    }
}

/// The net of a variable.
fn net(var: u32) -> AigLit {
    AigLit::new(var).unwrap_or(AigLit::FALSE)
}

impl<'v, 'p, 'a> Mapper<'v, 'p, 'a> {
    fn new(
        view: &'v AigView,
        patterns: &'p Patterns<'a>,
        timing: Option<&CoverTiming<'_>>,
    ) -> Self {
        let vars = view.first_and().saturating_add(view.ands().count() as u32);
        let nets = (vars as usize).saturating_mul(2);
        let mut mapper = Mapper {
            view,
            patterns,
            known: HashMap::new(),
            sites: vec![],
            ends: vec![0; view.first_and() as usize],
            choices: vec![Choice::Given; nets],
            readers: vec![0; nets],
            shares: vec![1.0; nets],
            flow: vec![0.0; nets],
            arrivals: vec![[0.0; 2]; nets],
            required: vec![ALWAYS; nets],
            timing: timing.map(|t| Times {
                gates: patterns
                    .gates()
                    .iter()
                    .map(|g| t.delays.of(g).to_vec())
                    .collect(),
                inverter: t
                    .delays
                    .of(patterns.inverter)
                    .first()
                    .copied()
                    .unwrap_or([NEVER; 2]),
                margins: t.margins.clone(),
                target: t.target,
            }),
        };
        for var in 0..vars {
            let share = f64::from(view.fanout(var).max(1));
            set(&mut mapper.shares, net(var), share);
            set(&mut mapper.shares, !net(var), share);
        }
        for var in 1..view.first_and() {
            set(&mut mapper.choices, !net(var), Choice::Invert);
            let index = (var as usize).saturating_sub(1);
            let arrival = timing.and_then(|t| t.arrivals.get(index)).copied();
            let arrival = [arrival.unwrap_or_default(); 2];
            set(&mut mapper.arrivals, net(var), arrival);
            let inverse = mapper.inverted(arrival);
            set(&mut mapper.arrivals, !net(var), inverse);
            mapper.set_input_flow(var);
        }
        mapper
    }

    fn set_input_flow(&mut self, var: u32) {
        let area = self.patterns.inverter.area;
        let inverse = !net(var);
        set(&mut self.flow, inverse, area / get(&self.shares, inverse));
    }

    fn choice(&self, lit: AigLit) -> Choice {
        let choice = self.choices.get(lit.code() as usize);
        choice.copied().unwrap_or(Choice::Given)
    }

    /// The edges after an inverter.
    fn inverted(&self, arrival: Edges) -> Edges {
        let timing = self.timing.as_ref();
        timing.map_or([0.0; 2], |t| through(&t.inverter, arrival))
    }

    fn required(&self, lit: AigLit) -> Edges {
        self.required
            .get(lit.code() as usize)
            .copied()
            .unwrap_or(ALWAYS)
    }

    /// When the output of a gate has its value. Of the inputs that can be exchanged, the
    /// latest net gets the fastest one, so the pattern may change.
    fn arrive(&self, site: &Site, pattern: &Pattern) -> (Edges, Pattern) {
        let mut pattern = *pattern;
        let Some(times) = &self.timing else {
            return ([0.0; 2], pattern);
        };
        let delays = times.gates.get(pattern.gate as usize);
        let delays = delays.map_or(&[][..], Vec::as_slice);
        let delay_of = |pin: usize| delays.get(pin).copied().unwrap_or([NEVER; 2]);
        let arrival = |(leaf, inverted): (u8, bool)| {
            let leaf = site.leaves.get(usize::from(leaf)).copied();
            get(
                &self.arrivals,
                net(leaf.unwrap_or_default()).invert_if(inverted),
            )
        };
        for group in self.patterns.groups(&pattern) {
            let mut pins = group.clone();
            let slowest = |pin: &usize| latest(delay_of(*pin).map(latest));
            pins.sort_by(|a, b| slowest(b).total_cmp(&slowest(a)));
            let nets = group.iter().filter_map(|pin| pattern.pins.get(*pin));
            let mut nets: Vec<(u8, bool)> = nets.copied().collect();
            nets.sort_by(|a, b| latest(arrival(*a)).total_cmp(&latest(arrival(*b))));
            for (pin, net) in pins.into_iter().zip(nets) {
                if let Some(place) = pattern.pins.get_mut(pin) {
                    *place = net;
                }
            }
        }
        let mut output = NEVER;
        for (delay, input) in delays.iter().zip(pattern.pins) {
            let [rise, fall] = through(delay, arrival(input));
            output = [output[0].max(rise), output[1].max(fall)];
        }
        (output, pattern)
    }

    /// Find the cuts, and make the first choice.
    fn find_sites(&mut self, limits: CutLimits) -> Result<(), CoverError> {
        let mut missing = None;
        let first = if self.timing.is_some() {
            Aim::Delay
        } else {
            Aim::Area
        };
        let mut ranked: Vec<(f64, Cut, Option<Use>)> = vec![];
        let mut by_delay: Vec<(f64, f64, Cut, Option<Use>)> = vec![];
        CutSets::new(self.view, limits, |var, cuts| {
            ranked.clear();
            by_delay.clear();
            for cut in cuts.iter() {
                let found = self.usage(cut);
                let cost = |aim: Aim| match &found {
                    Some(Use::Same(lit)) if aim == Aim::Area => get(&self.flow, *lit),
                    Some(Use::Same(lit)) => latest(get(&self.arrivals, *lit)),
                    Some(Use::Site(site)) => {
                        let best = [false, true].map(|i| self.best_by_flow(aim, site, 0, i));
                        let costs = best.into_iter().flatten().map(|d| match aim {
                            Aim::Area => d.cost,
                            Aim::Delay => latest(d.arrival),
                        });
                        costs.fold(f64::INFINITY, f64::min)
                    }
                    // It may still be a part of a good cut.
                    None => f64::INFINITY,
                };
                if self.timing.is_some() {
                    by_delay.push((cost(Aim::Delay), cost(Aim::Area), *cut, found));
                    continue;
                }
                let cost = cost(Aim::Area);
                ranked.push((cost, *cut, found));
            }
            ranked.sort_by(|a, b| {
                let size = |c: &Cut| c.leaves().len();
                a.0.total_cmp(&b.0)
                    .then_with(|| size(&a.1).cmp(&size(&b.1)))
                    .then_with(|| a.1.leaves().cmp(b.1.leaves()))
            });
            if self.timing.is_some() {
                ranked = both_kinds(&mut by_delay);
            }
            for (place, (_, cut, _)) in cuts.iter_mut().zip(&ranked) {
                *place = *cut;
            }
            let mut same = None;
            for (_, _, found) in ranked.iter().take(limits.cuts) {
                match found {
                    Some(Use::Same(lit)) => same = same.or(Some(*lit)),
                    Some(Use::Site(site)) => self.sites.push(*site),
                    None => {}
                }
            }
            self.ends.push(self.sites.len());
            if let Some(lit) = same {
                set(&mut self.choices, net(var), Choice::Same(lit));
                set(&mut self.choices, !net(var), Choice::Same(!lit));
            }
            if !self.choose_by_flow(var, first) {
                missing = missing.or(Some(var));
            }
        });
        missing.map_or(Ok(()), |var| Err(CoverError::NoCell(var)))
    }

    /// What `cut` can be used for. Leaves without effect are left out.
    fn usage(&mut self, cut: &Cut) -> Option<Use> {
        let patterns = self.patterns;
        let key = (cut.leaves().len(), cut.word());
        let known = self.known.entry(key).or_insert_with(|| {
            let (function, support) = cut.function()?.without_unused();
            if support.len() < 2 {
                let inverted = function.row(0);
                return Some(Known::Same(support.first().copied(), inverted));
            }
            let lists = [&function, &!&function].map(|f| patterns.find(f));
            let mut places = [None; MAX_CUT_LEAVES];
            for (place, leaf) in places.iter_mut().zip(support) {
                *place = Some(leaf);
            }
            (lists != [None, None]).then_some(Known::Cells { lists, places })
        });
        let leaf = |place: Option<usize>| place.and_then(|i| cut.leaves().get(i).copied());
        Some(match (*known)? {
            // The constant is variable 0.
            Known::Same(place, inverted) => {
                Use::Same(leaf(place).map_or(AigLit::FALSE, net).invert_if(inverted))
            }
            Known::Cells { lists, places } => Use::Site(Site {
                leaves: places.map(|place| leaf(place).unwrap_or_default()),
                lists,
            }),
        })
    }

    /// The patterns of a site for one polarity.
    fn patterns_of(&self, site: &Site, inverted: bool) -> &'p [Pattern] {
        let [plain, inverse] = site.lists;
        let list = if inverted { inverse } else { plain };
        list.map_or(&[], |number| self.patterns.list(number))
    }

    /// What drives the inputs of a gate.
    fn inputs(&self, site: &Site, pattern: &Pattern) -> impl Iterator<Item = AigLit> + use<> {
        let (leaves, pins) = (site.leaves, pattern.pins);
        let count = self.patterns.gate(pattern).inputs.len();
        pins.into_iter().take(count).map(move |(leaf, inverted)| {
            let leaf = leaves.get(usize::from(leaf)).copied().unwrap_or_default();
            net(leaf).invert_if(inverted)
        })
    }

    /// The best gate at one site, with the cost by area flow. It need not be in time.
    fn best_by_flow(&self, aim: Aim, site: &Site, number: u32, inverted: bool) -> Option<Driver> {
        self.best_in_time(aim, site, number, inverted, ALWAYS)
    }

    fn best_in_time(
        &self,
        aim: Aim,
        site: &Site,
        number: u32,
        inverted: bool,
        required: Edges,
    ) -> Option<Driver> {
        let options = self.patterns_of(site, inverted).iter().map(|pattern| {
            let inputs = self.inputs(site, pattern).map(|lit| get(&self.flow, lit));
            let cost = self.patterns.gate(pattern).area + inputs.sum::<f64>();
            let (arrival, pattern) = self.arrive(site, pattern);
            let site = number;
            Driver {
                cost,
                arrival,
                choice: Choice::Gate { site, pattern },
            }
        });
        options.reduce(|best, new| {
            if better(aim, &new, &best, required) {
                new
            } else {
                best
            }
        })
    }

    /// The numbers of the sites of a variable.
    fn sites_of(&self, var: u32) -> std::ops::Range<usize> {
        let var = var as usize;
        let start = var.checked_sub(1).and_then(|before| self.ends.get(before));
        let end = self.ends.get(var).copied().unwrap_or_default();
        start.copied().unwrap_or_default()..end
    }

    /// The best gate at all sites of a variable for one net, from the best of each site.
    fn best(
        &mut self,
        aim: Aim,
        lit: AigLit,
        mut of_site: impl FnMut(&mut Self, &Site, u32) -> Option<Driver>,
    ) -> Driver {
        let mut best = NONE;
        let required = self.required(lit);
        for number in self.sites_of(lit.var()) {
            let Some(site) = self.sites.get(number).copied() else {
                continue;
            };
            let found = of_site(self, &site, u32::try_from(number).unwrap_or_default());
            if let Some(new) = found
                && (matches!(best.choice, Choice::Invert) || better(aim, &new, &best, required))
            {
                best = new;
            }
        }
        best
    }

    /// Take the drivers of both polarities of a node.
    fn choose(&mut self, var: u32, drivers: [Driver; 2]) {
        for (lit, driver) in [net(var), !net(var)].into_iter().zip(drivers) {
            set(&mut self.choices, lit, driver.choice);
            set(&mut self.arrivals, lit, driver.arrival);
        }
    }

    /// The arrivals of a node that is the same as another one.
    fn copy_arrivals(&mut self, var: u32, of: AigLit) {
        for (lit, of) in [(net(var), of), (!net(var), !of)] {
            let arrival = get(&self.arrivals, of);
            set(&mut self.arrivals, lit, arrival);
        }
    }

    /// Choose the driver of both polarities, with the cost by area flow. Returns whether
    /// there is one.
    fn choose_by_flow(&mut self, var: u32, aim: Aim) -> bool {
        let lits = [net(var), !net(var)];
        if let Choice::Same(of) = self.choice(net(var)) {
            for (lit, of) in lits.into_iter().zip([of, !of]) {
                let flow = get(&self.flow, of);
                set(&mut self.flow, lit, flow);
            }
            self.copy_arrivals(var, of);
            return true;
        }
        let required = lits.map(|lit| self.required(lit));
        let [plain, inverse] = lits.map(|lit| {
            let required = self.required(lit);
            self.best(aim, lit, |m, site, number| {
                m.best_in_time(aim, site, number, lit.is_inverted(), required)
            })
        });
        let area = self.patterns.inverter.area;
        // An inverter shares the cost of the other polarity.
        let invert = |m: &Self, from: &Driver, lit| Driver {
            cost: from.cost / get(&m.shares, lit) + area,
            arrival: m.inverted(from.arrival),
            choice: Choice::Invert,
        };
        let to_plain = invert(self, &inverse, !net(var));
        let to_inverse = invert(self, &plain, net(var));
        // The one that stays a gate must be in time itself.
        let mut found = [plain, inverse];
        if in_time(inverse.arrival, required[1]) && better(aim, &to_plain, &plain, required[0]) {
            found[0] = to_plain;
        } else if better(aim, &to_inverse, &inverse, required[1]) {
            found[1] = to_inverse;
        }
        self.choose(var, found);
        for (lit, driver) in lits.into_iter().zip(found) {
            let flow = driver.cost / get(&self.shares, lit);
            set(&mut self.flow, lit, flow);
        }
        found.iter().all(|driver| driver.cost.is_finite())
    }

    /// The fastest cover sets the target, if it is not later.
    fn set_target(&mut self) {
        let fastest = self.delay();
        if let Some(times) = &mut self.timing {
            let target = times.target.unwrap_or(fastest);
            times.target = Some(target.max(fastest));
        }
    }

    /// When the last output has its value, with the time that is needed after it.
    fn delay(&self) -> f64 {
        let Some(times) = &self.timing else {
            return 0.0;
        };
        let margins = times.margins.iter().copied().chain(std::iter::repeat(0.0));
        let outputs = self.view.roots().iter().zip(margins);
        let ends = outputs.map(|(lit, margin)| latest(get(&self.arrivals, *lit)) + margin);
        ends.fold(0.0, f64::max)
    }

    /// Find when each net of the cover must have its value, from the outputs back.
    fn require(&mut self) {
        let Some(times) = self.timing.take() else {
            return;
        };
        self.required.fill(ALWAYS);
        let demand = |required: &mut Vec<Edges>, lit: AigLit, edges: Edges| {
            if let Some(old) = required.get_mut(lit.code() as usize) {
                *old = [old[0].min(edges[0]), old[1].min(edges[1])];
            }
        };
        let target = times.target.unwrap_or(f64::INFINITY);
        let margins = times.margins.iter().copied().chain(std::iter::repeat(0.0));
        for (lit, margin) in self.view.roots().iter().zip(margins) {
            demand(&mut self.required, *lit, [target - margin; 2]);
        }
        for var in self.view.ands().rev() {
            let lits = [net(var), !net(var)];
            // An inverter reads the other net, so it comes first.
            let is_inverter = |m: &Self, lit: &AigLit| matches!(m.choice(*lit), Choice::Invert);
            let (first, second): (Vec<_>, Vec<_>) =
                lits.into_iter().partition(|lit| is_inverter(self, lit));
            for lit in first.into_iter().chain(second) {
                if get(&self.readers, lit) == 0 {
                    continue;
                }
                let edges = self.required(lit);
                match self.choice(lit) {
                    Choice::Given => {}
                    Choice::Same(of) => demand(&mut self.required, of, edges),
                    Choice::Invert => {
                        demand(&mut self.required, !lit, back(&times.inverter, edges));
                    }
                    Choice::Gate { site, pattern } => {
                        let Some(site) = self.sites.get(site as usize).copied() else {
                            continue;
                        };
                        let delays = times.gates.get(pattern.gate as usize);
                        for (input, delay) in self
                            .inputs(&site, &pattern)
                            .zip(delays.into_iter().flatten())
                        {
                            demand(&mut self.required, input, back(delay, edges));
                        }
                    }
                }
            }
        }
        self.timing = Some(times);
    }

    fn flow_round(&mut self) {
        for var in 1..self.view.first_and() {
            self.set_input_flow(var);
        }
        for var in self.view.ands() {
            self.choose_by_flow(var, Aim::Area);
        }
    }

    /// Expect the readers of the last cover, but not only those: another cover has
    /// others.
    fn update_shares(&mut self) {
        for (share, readers) in self.shares.iter_mut().zip(&self.readers) {
            *share = ((*share + 2.0 * f64::from(*readers)) / 3.0).max(1.0);
        }
    }

    /// The area of the driver of a net, and what it reads.
    fn driver(&self, lit: AigLit) -> (f64, [Option<AigLit>; MAX_CUT_LEAVES]) {
        let mut reads = [None; MAX_CUT_LEAVES];
        let area = match self.choice(lit) {
            Choice::Given => 0.0,
            Choice::Same(of) => {
                reads = [Some(of), None, None, None, None, None];
                0.0
            }
            Choice::Invert => {
                reads = [Some(!lit), None, None, None, None, None];
                self.patterns.inverter.area
            }
            Choice::Gate { site, pattern } => {
                if let Some(site) = self.sites.get(site as usize) {
                    for (place, input) in reads.iter_mut().zip(self.inputs(site, &pattern)) {
                        *place = Some(input);
                    }
                }
                self.patterns.gate(&pattern).area
            }
        };
        (area, reads)
    }

    /// Add a reader to each of `nets`, and drivers for what had none. Returns the area
    /// that this adds.
    fn connect(&mut self, nets: impl IntoIterator<Item = AigLit>) -> f64 {
        let mut waiting: Vec<AigLit> = nets.into_iter().collect();
        let mut added = 0.0;
        while let Some(lit) = waiting.pop() {
            let readers = get(&self.readers, lit);
            set(&mut self.readers, lit, readers.saturating_add(1));
            if readers == 0 {
                let (area, reads) = self.driver(lit);
                added += area;
                waiting.extend(reads.into_iter().flatten());
            }
        }
        added
    }

    /// The opposite of [`connect`](Self::connect).
    fn disconnect(&mut self, nets: impl IntoIterator<Item = AigLit>) {
        let mut waiting: Vec<AigLit> = nets.into_iter().collect();
        while let Some(lit) = waiting.pop() {
            let readers = get(&self.readers, lit).saturating_sub(1);
            set(&mut self.readers, lit, readers);
            if readers == 0 {
                waiting.extend(self.driver(lit).1.into_iter().flatten());
            }
        }
    }

    /// Follow the choices from the outputs.
    fn count_readers(&mut self) {
        self.readers.fill(0);
        self.connect(self.view.roots().to_vec());
    }

    /// The best gate at one site by the area that it really adds.
    fn best_by_area(&mut self, site: &Site, number: u32, lit: AigLit) -> Option<Driver> {
        let mut best: Option<Driver> = None;
        let required = self.required(lit);
        for pattern in self.patterns_of(site, lit.is_inverted()) {
            let area = self.patterns.gate(pattern).area;
            let (arrival, pattern) = self.arrive(site, pattern);
            // Even if the inputs were free, it would not be better.
            let mut new = Driver {
                cost: area,
                arrival,
                choice: Choice::Gate {
                    site: number,
                    pattern,
                },
            };
            if best.is_some_and(|b| !better(Aim::Area, &new, &b, required)) {
                continue;
            }
            new.cost += self.connect(self.inputs(site, &pattern));
            self.disconnect(self.inputs(site, &pattern));
            if best.is_none_or(|b| better(Aim::Area, &new, &b, required)) {
                best = Some(new);
            }
        }
        best
    }

    fn best_area(&mut self, lit: AigLit) -> Driver {
        self.best(Aim::Area, lit, |m, site, number| {
            m.best_by_area(site, number, lit)
        })
    }

    /// Choose again for each node that the cover needs, by the area that it adds to the
    /// rest of the cover. So the area never grows.
    fn exact_round(&mut self) {
        for var in self.view.ands() {
            let lits = [net(var), !net(var)];
            if let Choice::Same(of) = self.choice(net(var)) {
                self.copy_arrivals(var, of);
                continue;
            }
            if lits.iter().all(|lit| get(&self.readers, *lit) == 0) {
                self.choose_by_flow(var, Aim::Area);
                continue;
            }
            self.choose_by_area(var);
        }
    }

    /// Add readers to what a driver reads, or take them away.
    fn connect_driver(&mut self, lit: AigLit, connect: bool) {
        let reads = self.driver(lit).1.into_iter().flatten();
        if connect {
            self.connect(reads);
        } else {
            self.disconnect(reads);
        }
    }

    fn choose_by_area(&mut self, var: u32) {
        let lits = [net(var), !net(var)];
        // Take the node out of the cover. An inverter between the two goes first, so
        // that only readers outside of the node are left.
        for lit in lits {
            if matches!(self.choice(lit), Choice::Invert) && get(&self.readers, lit) > 0 {
                self.disconnect([!lit]);
            }
        }
        for lit in lits {
            if !matches!(self.choice(lit), Choice::Invert) && get(&self.readers, lit) > 0 {
                self.connect_driver(lit, false);
            }
        }
        let needed = lits.map(|lit| get(&self.readers, lit) > 0);
        let found = lits.map(|lit| self.best_area(lit));
        let area = self.patterns.inverter.area;
        let required = lits.map(|lit| self.required(lit));
        // An inverter that reads the gate `from`.
        let invert = |m: &Self, from: &Driver, cost: f64| Driver {
            cost: cost + area,
            arrival: m.inverted(from.arrival),
            choice: Choice::Invert,
        };
        let [plain, inverse] = found;
        let chosen = match needed {
            [true, true] => self.choose_both(lits, found),
            [true, false] | [false, true] => {
                let (gate, other, required) = if needed[0] {
                    (plain, inverse, required[0])
                } else {
                    (inverse, plain, required[1])
                };
                let through = invert(self, &other, other.cost);
                let (gate, other) = if better(Aim::Area, &through, &gate, required) {
                    (through, other)
                } else {
                    // The other one is not needed now. If it is later, this one is there.
                    let later = invert(self, &gate, 0.0);
                    let better = better(Aim::Area, &other, &later, ALWAYS);
                    (gate, if better { other } else { later })
                };
                if needed[0] {
                    [gate, other]
                } else {
                    [other, gate]
                }
            }
            [false, false] => found,
        };
        self.choose(var, chosen);
        // Put it back, the inverter last.
        for (lit, needed) in lits.into_iter().zip(needed) {
            if needed && !matches!(self.choice(lit), Choice::Invert) {
                self.connect_driver(lit, true);
            }
        }
        for (lit, needed) in lits.into_iter().zip(needed) {
            if needed && matches!(self.choice(lit), Choice::Invert) {
                self.connect([!lit]);
            }
        }
    }

    /// The drivers of a node that is needed in both polarities, from the best gate for
    /// each: one gate and an inverter, or two gates.
    fn choose_both(&mut self, lits: [AigLit; 2], found: [Driver; 2]) -> [Driver; 2] {
        let area = self.patterns.inverter.area;
        let required = lits.map(|lit| self.required(lit));
        let [plain, inverse] = found;
        let inverse_first = better(Aim::Area, &inverse, &plain, ALWAYS);
        let order = if inverse_first { [1, 0] } else { [0, 1] };
        let mut best: Option<(bool, f64, [Driver; 2])> = None;
        let mut offer = |total: f64, drivers: [Driver; 2]| {
            let mut both = drivers.iter().zip(&required);
            let good = both.all(|(d, r)| in_time(d.arrival, *r));
            let better =
                best.is_none_or(|(g, cost, _)| (good && !g) || (good == g && less(total, cost)));
            if better {
                best = Some((good, total, drivers));
            }
        };
        let pair = |first: usize, gate: Driver, second: Driver| {
            if first == 0 {
                [gate, second]
            } else {
                [second, gate]
            }
        };
        for first in order {
            let gate = if first == 0 { plain } else { inverse };
            let inverter = Driver {
                cost: area,
                arrival: self.inverted(gate.arrival),
                choice: Choice::Invert,
            };
            offer(gate.cost + area, pair(first, gate, inverter));
        }
        // The second gate can use what the first one needs.
        let [first, second] = order;
        if let (Some(lit), Some(other)) = (lits.get(first), lits.get(second)) {
            let gate = if first == 0 { plain } else { inverse };
            set(&mut self.choices, *lit, gate.choice);
            self.connect_driver(*lit, true);
            let with_first = self.best_area(*other);
            self.connect_driver(*lit, false);
            offer(gate.cost + with_first.cost, pair(first, gate, with_first));
        }
        best.map_or(found, |(_, _, drivers)| drivers)
    }

    /// The net that really drives `lit`.
    fn resolve(&self, mut lit: AigLit) -> AigLit {
        while let Choice::Same(of) = self.choice(lit) {
            lit = of;
        }
        lit
    }

    fn cover(&self) -> Cover<'a> {
        let mut cells = vec![];
        for var in (1..self.view.first_and()).chain(self.view.ands()) {
            let mut inverters = vec![];
            for lit in [net(var), !net(var)] {
                if get(&self.readers, lit) == 0 {
                    continue;
                }
                let reads = self.driver(lit).1.into_iter().flatten();
                let inputs = reads.map(|read| self.resolve(read)).collect();
                let output = lit;
                match self.choice(lit) {
                    Choice::Given | Choice::Same(_) => {}
                    Choice::Invert => {
                        let gate = self.patterns.inverter;
                        inverters.push(CoverCell {
                            gate,
                            inputs,
                            output,
                        });
                    }
                    Choice::Gate { pattern, .. } => {
                        let gate = self.patterns.gate(&pattern);
                        cells.push(CoverCell {
                            gate,
                            inputs,
                            output,
                        });
                    }
                }
            }
            cells.append(&mut inverters);
        }
        let outputs = self.view.roots().iter();
        Cover {
            cells,
            outputs: outputs.map(|lit| self.resolve(*lit)).collect(),
            delay: self.timing.is_some().then(|| self.delay()),
        }
    }
}
