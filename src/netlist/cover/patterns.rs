//! Every way in which a gate computes a function, with each inversion that it needs.

use std::collections::HashMap;

use crate::{
    netlist::gate_set::{GateSet, LibraryGate},
    synth::{MAX_CUT_LEAVES, NpnClass, TruthTable},
};

/// One gate, and what drives its inputs.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pattern {
    /// The number of the gate in [`Patterns`].
    pub gate: u32,
    /// For each input of the gate: the leaf, and whether it is inverted.
    pub pins: [(u8, bool); MAX_CUT_LEAVES],
    /// Which leaves are inverted.
    mask: u8,
}

/// The patterns for each function. None needs an inverter at the output: that is a
/// pattern of the inverse function.
///
/// In contrast to [`GateSet::matches`], this has every set of inversions. For example,
/// an XOR can also have two inverted inputs. That matters when a leaf is only there in
/// one polarity.
pub(super) struct Patterns<'a> {
    gates: Vec<&'a LibraryGate>,
    lists: Vec<Vec<Pattern>>,
    /// By the number of inputs and the word of the function.
    index: HashMap<(usize, u64), u32>,
    pub inverter: &'a LibraryGate,
    /// For each gate, the inputs that can be exchanged with each other. A gate where
    /// none can has no groups.
    groups: Vec<Vec<Vec<usize>>>,
}

impl<'a> Patterns<'a> {
    /// `None` if there is no inverter. Of the gates with one function only the
    /// cheapest is taken.
    pub fn new(set: &'a GateSet) -> Option<Self> {
        let inverters = set
            .gates()
            .filter(|g| g.inputs.len() == 1 && g.function.row(0));
        let mut patterns = Patterns {
            gates: vec![],
            lists: vec![],
            index: HashMap::new(),
            groups: vec![],
            inverter: inverters.min_by(|a, b| a.area.total_cmp(&b.area))?,
        };
        for gates in set.classes() {
            let mut seen: Vec<&TruthTable> = vec![];
            // The cheapest comes first.
            for gate in gates.iter().filter(|g| g.inputs.len() > 1) {
                if !seen.contains(&&gate.function) {
                    seen.push(&gate.function);
                    patterns.add(gate);
                }
            }
        }
        Some(patterns)
    }

    fn add(&mut self, gate: &'a LibraryGate) {
        let (Some((class, _)), Ok(number)) = (
            NpnClass::of(&gate.function),
            u32::try_from(self.gates.len()),
        ) else {
            return;
        };
        self.gates.push(gate);
        self.groups.push(symmetries(&gate.function));
        class.members(|word, transform| {
            let connection = gate.connect(&transform);
            if connection.output_inverted {
                return;
            }
            let mut pattern = Pattern {
                gate: number,
                pins: [(0, false); MAX_CUT_LEAVES],
                mask: 0,
            };
            for (pin, (leaf, inverted)) in pattern.pins.iter_mut().zip(&connection.inputs) {
                *pin = (u8::try_from(*leaf).unwrap_or_default(), *inverted);
                if *inverted {
                    pattern.mask |= 1_u8.checked_shl(u32::from(pin.0)).unwrap_or_default();
                }
            }
            let next = u32::try_from(self.lists.len()).unwrap_or(u32::MAX);
            let list = *self.index.entry((class.inputs(), word)).or_insert(next);
            if list == next {
                self.lists.push(vec![]);
            }
            // Another order of the inputs only makes a difference for the delay, and
            // `groups` is for that.
            if let Some(list) = self.lists.get_mut(list as usize)
                && !list
                    .iter()
                    .any(|p| p.mask == pattern.mask && p.gate == number)
            {
                list.push(pattern);
            }
        });
    }

    /// The number of the list for a function in which every input makes a difference.
    pub fn find(&self, function: &TruthTable) -> Option<u32> {
        let key = (function.inputs(), function.as_word()?);
        self.index.get(&key).copied()
    }

    pub fn list(&self, number: u32) -> &[Pattern] {
        self.lists.get(number as usize).map_or(&[], Vec::as_slice)
    }

    /// The groups of inputs that can be exchanged.
    pub fn groups(&self, pattern: &Pattern) -> &[Vec<usize>] {
        let groups = self.groups.get(pattern.gate as usize);
        groups.map_or(&[], Vec::as_slice)
    }

    pub fn gates(&self) -> &[&'a LibraryGate] {
        &self.gates
    }

    pub fn gate(&self, pattern: &Pattern) -> &'a LibraryGate {
        // The number is always one from `add`.
        let gate = self.gates.get(pattern.gate as usize);
        gate.copied().unwrap_or(self.inverter)
    }
}

/// Groups of at least two inputs, of which any two can change places without an effect.
fn symmetries(function: &TruthTable) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = vec![];
    for input in 0..function.inputs() {
        let group = groups.iter_mut().find(|group| {
            let first = group.first();
            first.is_some_and(|first| function.swap(*first, input) == *function)
        });
        match group {
            Some(group) => group.push(input),
            None => groups.push(vec![input]),
        }
    }
    groups.retain(|group| group.len() > 1);
    groups
}
