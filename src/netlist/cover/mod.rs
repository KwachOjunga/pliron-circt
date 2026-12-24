//! Choosing cells for a graph, for the least area
//! (`docs/netlist_dialect.md`, "The cover").
//!
//! See Mishchenko, Chatterjee, Brayton, "Improvements to technology mapping for
//! LUT-based FPGAs" (IEEE TCAD 2007), for area flow and exact area.

mod map;
mod patterns;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use thiserror::Error;

use super::gate_set::{GateSet, LibraryGate};
use crate::synth::{Aig, AigLit, AigView, AigerError, Cut, CutLimits, CutSets, MAX_CUT_LEAVES};
pub use map::map_for_area;
use patterns::{Pattern, Patterns};

/// Why a graph could not be mapped.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum CoverError {
    #[error("the library has no inverter")]
    NoInverter,
    #[error("the library has no cell for variable {0}, not even for the AND of two inputs")]
    NoCell(u32),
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
}

impl<'a> Cover<'a> {
    /// Cover `aig` with the gates of `set`, for the least area.
    ///
    /// Delay and drive strength have no influence. The cost is the area of the cells,
    /// with inverters. A constant costs nothing.
    pub fn new(aig: &Aig, set: &'a GateSet, effort: CoverEffort) -> Result<Self, CoverError> {
        let view = AigView::new(aig)?;
        let patterns = Patterns::new(set).ok_or(CoverError::NoInverter)?;
        let mut mapper = Mapper::new(&view, &patterns);
        mapper.find_sites(effort.cuts)?;
        mapper.count_readers();
        for _ in 0..effort.flow_rounds {
            mapper.update_shares();
            mapper.flow_round();
            mapper.count_readers();
        }
        for _ in 0..effort.exact_rounds {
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
    fn new(view: &'v AigView, patterns: &'p Patterns<'a>) -> Self {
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
        };
        for var in 0..vars {
            let share = f64::from(view.fanout(var).max(1));
            set(&mut mapper.shares, net(var), share);
            set(&mut mapper.shares, !net(var), share);
        }
        for var in 1..view.first_and() {
            set(&mut mapper.choices, !net(var), Choice::Invert);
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

    /// Find the cuts, and make the first choice by area flow.
    fn find_sites(&mut self, limits: CutLimits) -> Result<(), CoverError> {
        let mut missing = None;
        let mut ranked: Vec<(f64, Cut, Option<Use>)> = vec![];
        CutSets::new(self.view, limits, |var, cuts| {
            ranked.clear();
            for cut in cuts.iter() {
                let found = self.usage(cut);
                let cost = match &found {
                    Some(Use::Same(lit)) => get(&self.flow, *lit),
                    Some(Use::Site(site)) => {
                        let cost = |inverted| self.best_by_flow(site, 0, inverted);
                        let costs = [cost(false), cost(true)].into_iter().flatten();
                        costs.map(|(c, _)| c).fold(f64::INFINITY, f64::min)
                    }
                    // It may still be a part of a good cut.
                    None => f64::INFINITY,
                };
                ranked.push((cost, *cut, found));
            }
            ranked.sort_by(|a, b| {
                let size = |c: &Cut| c.leaves().len();
                a.0.total_cmp(&b.0)
                    .then_with(|| size(&a.1).cmp(&size(&b.1)))
                    .then_with(|| a.1.leaves().cmp(b.1.leaves()))
            });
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
            if !self.choose_by_flow(var) {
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

    /// The best gate at one site by area flow, with its cost.
    fn best_by_flow(&self, site: &Site, number: u32, inverted: bool) -> Option<(f64, Choice)> {
        let costs = self.patterns_of(site, inverted).iter().map(|pattern| {
            let inputs = self.inputs(site, pattern).map(|lit| get(&self.flow, lit));
            let cost = self.patterns.gate(pattern).area + inputs.sum::<f64>();
            let (site, pattern) = (number, *pattern);
            (cost, Choice::Gate { site, pattern })
        });
        costs.reduce(|best, new| if less(new.0, best.0) { new } else { best })
    }

    /// The numbers of the sites of a variable.
    fn sites_of(&self, var: u32) -> std::ops::Range<usize> {
        let var = var as usize;
        let start = var.checked_sub(1).and_then(|before| self.ends.get(before));
        let end = self.ends.get(var).copied().unwrap_or_default();
        start.copied().unwrap_or_default()..end
    }

    /// The best gate at all sites of a variable, by a cost for each site.
    fn best(
        &mut self,
        var: u32,
        mut cost: impl FnMut(&mut Self, &Site, u32) -> Option<(f64, Choice)>,
    ) -> (f64, Choice) {
        let mut best = (f64::INFINITY, Choice::Invert);
        for number in self.sites_of(var) {
            let Some(site) = self.sites.get(number).copied() else {
                continue;
            };
            let found = cost(self, &site, u32::try_from(number).unwrap_or_default());
            if let Some(new) = found
                && less(new.0, best.0)
            {
                best = new;
            }
        }
        best
    }

    /// Choose the driver of both polarities by area flow. Returns whether there is one.
    fn choose_by_flow(&mut self, var: u32) -> bool {
        let lits = [net(var), !net(var)];
        if let Choice::Same(of) = self.choice(net(var)) {
            for (lit, of) in lits.into_iter().zip([of, !of]) {
                let flow = get(&self.flow, of);
                set(&mut self.flow, lit, flow);
            }
            return true;
        }
        let mut found = [false, true].map(|inverted| {
            self.best(var, |m, site, number| {
                m.best_by_flow(site, number, inverted)
            })
        });
        let area = self.patterns.inverter.area;
        // An inverter shares the cost of the other polarity.
        let [plain, inverse] = &mut found;
        let through = |cost: f64, lit| cost / get(&self.shares, lit) + area;
        if less(through(inverse.0, !net(var)), plain.0) {
            *plain = (through(inverse.0, !net(var)), Choice::Invert);
        } else if less(through(plain.0, net(var)), inverse.0) {
            *inverse = (through(plain.0, net(var)), Choice::Invert);
        }
        let known = plain.0.is_finite() && inverse.0.is_finite();
        for (lit, (cost, choice)) in lits.into_iter().zip(found) {
            set(&mut self.choices, lit, choice);
            let flow = cost / get(&self.shares, lit);
            set(&mut self.flow, lit, flow);
        }
        known
    }

    fn flow_round(&mut self) {
        for var in 1..self.view.first_and() {
            self.set_input_flow(var);
        }
        for var in self.view.ands() {
            self.choose_by_flow(var);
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
    fn best_by_area(&mut self, site: &Site, number: u32, inverted: bool) -> Option<(f64, Choice)> {
        let mut best: Option<(f64, Choice)> = None;
        for pattern in self.patterns_of(site, inverted) {
            let area = self.patterns.gate(pattern).area;
            if best.is_some_and(|b| !less(area, b.0)) {
                continue;
            }
            let cost = area + self.connect(self.inputs(site, pattern));
            self.disconnect(self.inputs(site, pattern));
            if best.is_none_or(|b| less(cost, b.0)) {
                let (site, pattern) = (number, *pattern);
                best = Some((cost, Choice::Gate { site, pattern }));
            }
        }
        best
    }

    fn best_area(&mut self, var: u32, inverted: bool) -> (f64, Choice) {
        self.best(var, |m, site, number| {
            m.best_by_area(site, number, inverted)
        })
    }

    /// Choose again for each node that the cover needs, by the area that it adds to the
    /// rest of the cover. So the area never grows.
    fn exact_round(&mut self) {
        for var in self.view.ands() {
            let lits = [net(var), !net(var)];
            if matches!(self.choice(net(var)), Choice::Same(_)) {
                continue;
            }
            if lits.iter().all(|lit| get(&self.readers, *lit) == 0) {
                self.choose_by_flow(var);
                continue;
            }
            self.choose_by_area(var);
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
                let reads = self.driver(lit).1;
                self.disconnect(reads.into_iter().flatten());
            }
        }
        let needed = lits.map(|lit| get(&self.readers, lit) > 0);
        let area = self.patterns.inverter.area;
        let mut found = [false, true].map(|inverted| self.best_area(var, inverted));
        let [plain, inverse] = found;
        let invert = (area, Choice::Invert);
        match needed {
            // With both, the second gate can use what the first one needs.
            [true, true] => {
                let first = usize::from(less(inverse.0, plain.0));
                let (lit, other) = if first == 0 {
                    (lits[0], lits[1])
                } else {
                    (lits[1], lits[0])
                };
                let best = if first == 0 { plain } else { inverse };
                set(&mut self.choices, lit, best.1);
                let reads = self.driver(lit).1;
                self.connect(reads.into_iter().flatten());
                let second = self.best_area(var, first == 0);
                self.disconnect(reads.into_iter().flatten());
                let second = if less(second.0, area) { second } else { invert };
                found = if first == 0 {
                    [plain, second]
                } else {
                    [second, inverse]
                };
                debug_assert!(lit == !other);
            }
            [true, false] if less(inverse.0 + area, plain.0) => found[0] = invert,
            [false, true] if less(plain.0 + area, inverse.0) => found[1] = invert,
            // The other one is not needed now. If it is later, this one is there.
            [true, false] => {
                if !less(inverse.0, area) {
                    found[1] = invert;
                }
            }
            _ => {
                if !less(plain.0, area) {
                    found[0] = invert;
                }
            }
        }
        for (lit, (_, choice)) in lits.into_iter().zip(found) {
            set(&mut self.choices, lit, choice);
        }
        // Put it back, the inverter last.
        for (lit, needed) in lits.into_iter().zip(needed) {
            if needed && !matches!(self.choice(lit), Choice::Invert) {
                let reads = self.driver(lit).1;
                self.connect(reads.into_iter().flatten());
            }
        }
        for (lit, needed) in lits.into_iter().zip(needed) {
            if needed && matches!(self.choice(lit), Choice::Invert) {
                self.connect([!lit]);
            }
        }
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
        }
    }
}
