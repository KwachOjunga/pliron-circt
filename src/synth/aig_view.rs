//! What a mapper asks about an [`Aig`] at every step: operands, levels and
//! readers, by the number of the variable.

use super::aiger::{Aig, AigLit, AigerError};

/// The combinational logic of an [`Aig`], with what can be computed once.
///
/// A latch is cut: what it holds is an input, and its next value is a root. The
/// variables are those of the `Aig`, so each operand has a lower one than its
/// reader, and a pass in the order of the variables sees operands first. A node
/// takes 16 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AigView {
    /// For each variable. Those that are not an AND have twice the constant 0.
    fanins: Vec<[AigLit; 2]>,
    levels: Vec<u32>,
    fanouts: Vec<u32>,
    first_and: u32,
    roots: Vec<AigLit>,
}

impl AigView {
    /// Fails if the graph is not [valid](Aig::check).
    pub fn new(aig: &Aig) -> Result<Self, AigerError> {
        aig.check()?;
        let first_and = aig.and_var(0)?;
        let leaves = first_and as usize;
        let size = leaves.saturating_add(aig.ands.len());
        let mut fanins = Vec::with_capacity(size);
        fanins.resize(leaves, [AigLit::FALSE; 2]);
        fanins.extend_from_slice(&aig.ands);
        let mut levels = Vec::with_capacity(size);
        levels.resize(leaves, 0_u32);
        let mut fanouts = vec![0_u32; size];
        let mut read = |lit: AigLit| {
            if let Some(count) = fanouts.get_mut(lit.var() as usize) {
                *count = count.saturating_add(1);
            }
        };
        for [a, b] in &aig.ands {
            let level = |lit: &AigLit| levels.get(lit.var() as usize).copied().unwrap_or_default();
            levels.push(level(a).max(level(b)).saturating_add(1));
            read(*a);
            read(*b);
        }
        let outputs = aig.outputs.iter().map(|o| o.lit);
        let roots: Vec<AigLit> = outputs.chain(aig.latches.iter().map(|l| l.next)).collect();
        roots.iter().copied().for_each(&mut read);
        Ok(AigView {
            fanins,
            levels,
            fanouts,
            first_and,
            roots,
        })
    }

    /// The first variable that is an AND. Those before are the constant 0, the inputs
    /// and the latches.
    pub fn first_and(&self) -> u32 {
        self.first_and
    }

    /// The operands of the AND `var`. `None` if it is something else.
    pub fn fanins(&self, var: u32) -> Option<[AigLit; 2]> {
        let is_and = var >= self.first_and;
        is_and.then(|| self.fanins.get(var as usize).copied())?
    }

    /// The variables of the ANDs, each after those it reads.
    pub fn ands(&self) -> impl DoubleEndedIterator<Item = u32> + use<> {
        let end = u32::try_from(self.fanins.len()).unwrap_or(u32::MAX);
        self.first_and..end
    }

    /// The most ANDs on a path from an input to this variable, with itself.
    pub fn level(&self, var: u32) -> u32 {
        self.levels.get(var as usize).copied().unwrap_or_default()
    }

    /// How many operands and roots read the variable, inverted or not.
    pub fn fanout(&self, var: u32) -> u32 {
        self.fanouts.get(var as usize).copied().unwrap_or_default()
    }

    /// What must be computed: the outputs, and then the next value of each latch.
    pub fn roots(&self) -> &[AigLit] {
        &self.roots
    }

    /// The highest level of a root.
    pub fn depth(&self) -> u32 {
        let levels = self.roots.iter().map(|lit| self.level(lit.var()));
        levels.max().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{AigOutput, Latch, LatchInit};

    fn lit(var: u32) -> AigLit {
        AigLit::new(var).unwrap()
    }

    /// Two inputs (1, 2), a latch (3), and the ANDs 4 to 6, of which 6 is not read.
    fn graph() -> Aig {
        let output = |lit| AigOutput { lit, name: None };
        Aig {
            inputs: vec![None, None],
            latches: vec![Latch {
                next: lit(5),
                init: LatchInit::Zero,
                name: None,
            }],
            ands: vec![[!lit(2), lit(1)], [lit(4), !lit(3)], [lit(5), !lit(4)]],
            outputs: vec![output(!lit(5)), output(lit(1)), output(AigLit::TRUE)],
        }
    }

    #[test]
    fn a_view_counts_levels_and_readers() {
        let view = AigView::new(&graph()).unwrap();
        assert_eq!(view.ands().collect::<Vec<_>>(), [4, 5, 6]);
        let levels: Vec<u32> = (0..7).map(|v| view.level(v)).collect();
        assert_eq!(levels, [0, 0, 0, 0, 1, 2, 3]);
        let fanouts: Vec<u32> = (0..7).map(|v| view.fanout(v)).collect();
        assert_eq!(fanouts, [1, 2, 1, 1, 2, 3, 0]);
        assert_eq!(view.roots(), [!lit(5), lit(1), AigLit::TRUE, lit(5)]);
        assert_eq!(view.depth(), 2, "nothing reads the highest AND");
        assert_eq!(view.fanins(3), None);
        assert_eq!(view.fanins(5), Some([lit(4), !lit(3)]));
        assert_eq!(view.fanins(7), None);
    }

    #[test]
    fn an_empty_graph_has_a_view() {
        let view = AigView::new(&Aig::default()).unwrap();
        assert_eq!((view.ands().count(), view.depth()), (0, 0));
    }

    #[test]
    fn a_wrong_graph_is_refused() {
        let mut aig = graph();
        aig.ands[0] = [lit(5), lit(1)];
        assert!(AigView::new(&aig).is_err());
    }
}
