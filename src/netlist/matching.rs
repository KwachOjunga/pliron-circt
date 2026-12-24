//! Which cells can compute the function of a cut (Boolean matching).

use super::gate_set::{GateSet, LibraryGate};
use crate::synth::{AigLit, Cut, NpnTransform};

/// What can take the place of the logic between a cut and its node.
#[derive(Clone, Debug, PartialEq)]
pub enum CutMatch<'a> {
    /// Nothing is needed: the node is always this value.
    Constant(bool),
    /// The node is only one of the leaves, or its inverse.
    Leaf(AigLit),
    /// One of these cells.
    Gates(CutGates<'a>),
}

/// The cells that can compute the function of a cut.
#[derive(Clone, Debug, PartialEq)]
pub struct CutGates<'a> {
    gates: &'a [LibraryGate],
    /// The leaves that the function depends on.
    leaves: Vec<u32>,
    transform: NpnTransform,
}

impl<'a> CutGates<'a> {
    /// At least one, the cheapest first.
    pub fn gates(&self) -> &'a [LibraryGate] {
        self.gates
    }

    /// The leaves that the function depends on. There may be more in the cut.
    pub fn leaves(&self) -> &[u32] {
        &self.leaves
    }

    /// How to connect one of the [`gates`](Self::gates): what drives each of its
    /// [`inputs`](LibraryGate::inputs), and whether its output is the inverse of the
    /// node. An inverted literal needs an inverter, or a cell that computes the
    /// inverse of that leaf.
    pub fn connect(&self, gate: &LibraryGate) -> (Vec<AigLit>, bool) {
        let connection = gate.connect(&self.transform);
        let literal = |(leaf, inverted): &(usize, bool)| {
            let leaf = self.leaves.get(*leaf).and_then(|var| AigLit::new(*var));
            leaf.map(|lit| lit.invert_if(*inverted))
        };
        let inputs = connection.inputs.iter().filter_map(literal).collect();
        (inputs, connection.output_inverted)
    }
}

impl GateSet {
    /// Find the cells for a cut. `None` if the library has none, not even with
    /// inverters at the inputs and the output.
    ///
    /// Leaves that make no difference are left out. This can happen when the graph has
    /// redundant logic, and a smaller cell is then enough.
    pub fn match_cut(&self, cut: &Cut) -> Option<CutMatch<'_>> {
        let (function, support) = cut.function()?.without_unused();
        let leaves = support.iter().filter_map(|i| cut.leaves().get(*i));
        let leaves: Vec<u32> = leaves.copied().collect();
        match leaves.as_slice() {
            [] => return Some(CutMatch::Constant(function.row(0))),
            [leaf] => {
                let leaf = AigLit::new(*leaf)?;
                return Some(CutMatch::Leaf(leaf.invert_if(function.row(0))));
            }
            _ => {}
        }
        let (gates, transform) = self.find(&function)?;
        Some(CutMatch::Gates(CutGates {
            gates,
            leaves,
            transform,
        }))
    }
}
