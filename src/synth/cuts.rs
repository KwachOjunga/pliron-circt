//! Cuts: the ways to compute a node from a few others.
//!
//! See Mishchenko, Cho, Chatterjee, Brayton, "Combinational and sequential
//! mapping with priority cuts" (ICCAD 2007).

use super::{
    aig_view::AigView,
    aiger::AigLit,
    truth_table::{TruthTable, swap_in_word},
};

/// The most leaves of a [`Cut`]: as many inputs as fit in one word of a truth table.
pub const MAX_CUT_LEAVES: usize = 6;

/// A few variables, the leaves, that every path from the inputs to a node goes
/// through, and the function of the node in terms of them.
///
/// One cell that computes the function can replace all the nodes between.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cut {
    /// Increasing. Those after `size` are 0.
    leaves: [u32; MAX_CUT_LEAVES],
    size: u8,
    /// The truth table, repeated to fill the word. Leaf `i` is input `i`.
    function: u64,
}

impl Cut {
    /// The constant 0, which needs no leaves.
    const ZERO: Cut = Cut {
        leaves: [0; MAX_CUT_LEAVES],
        size: 0,
        function: 0,
    };

    /// The cut with only the node itself.
    fn trivial(var: u32) -> Self {
        let mut cut = Cut::ZERO;
        if let Some(first) = cut.leaves.first_mut() {
            *first = var;
        }
        cut.size = 1;
        cut.function = super::truth_table::INPUT_WORDS[0];
        cut
    }

    /// The variables, in increasing order.
    pub fn leaves(&self) -> &[u32] {
        self.leaves.get(..usize::from(self.size)).unwrap_or(&[])
    }

    /// The function of the leaves. It may not depend on all of them.
    pub fn function(&self) -> Option<TruthTable> {
        TruthTable::from_bits(self.leaves().len(), self.function)
    }

    /// The function as a word, for a table. See [`TruthTable::as_word`].
    pub fn word(&self) -> u64 {
        self.function
    }

    /// Whether every leaf is also one of `other`. Then `other` is of no use.
    fn dominates(&self, other: &Cut) -> bool {
        let mut rest = other.leaves().iter();
        self.size <= other.size && self.leaves().iter().all(|leaf| rest.any(|l| l == leaf))
    }

    /// The cut of an AND, from a cut of each operand. `None` if it has more than
    /// `most` leaves.
    fn merge(a: (&Cut, bool), b: (&Cut, bool), most: usize) -> Option<Cut> {
        let mut leaves = [0; MAX_CUT_LEAVES];
        // Where each leaf of the operands goes.
        let (mut to_a, mut to_b) = ([0; MAX_CUT_LEAVES], [0; MAX_CUT_LEAVES]);
        let (mut left, mut right) = (
            a.0.leaves().iter().peekable(),
            b.0.leaves().iter().peekable(),
        );
        let (mut places_a, mut places_b) = (to_a.iter_mut(), to_b.iter_mut());
        let mut size = 0_usize;
        loop {
            let least = match (left.peek(), right.peek()) {
                (Some(x), Some(y)) => **x.min(y),
                (Some(x), None) | (None, Some(x)) => **x,
                (None, None) => break,
            };
            if size >= most {
                return None;
            }
            *leaves.get_mut(size)? = least;
            if left.next_if(|x| **x == least).is_some() {
                *places_a.next()? = size;
            }
            if right.next_if(|x| **x == least).is_some() {
                *places_b.next()? = size;
            }
            size = size.saturating_add(1);
        }
        let operand = |(cut, inverted): (&Cut, bool), places: &[usize; MAX_CUT_LEAVES]| {
            // The last leaf first, so that its new place is free.
            let moves = places.iter().enumerate().take(usize::from(cut.size)).rev();
            let word = moves.fold(cut.function, |word, (from, to)| {
                if from == *to {
                    word
                } else {
                    swap_in_word(word, from, *to)
                }
            });
            if inverted { !word } else { word }
        };
        Some(Cut {
            leaves,
            size: u8::try_from(size).ok()?,
            function: operand(a, &to_a) & operand(b, &to_b),
        })
    }
}

/// How many cuts to look for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutLimits {
    /// The most leaves of a cut, at most [`MAX_CUT_LEAVES`].
    pub leaves: usize,
    /// The most cuts of a node, without the one that is only the node itself. This
    /// bounds the time and the space for each node.
    pub cuts: usize,
    /// Whether to keep a cut that has all the leaves of another one.
    ///
    /// For lookup tables it is of no use. For cells it can be: `a ^ b` from `a`, `b` and
    /// `a & b` is a small cell, and the third one may be there already. Two cuts can then
    /// have the same leaves and different functions, which are equal for all values that
    /// the leaves can have.
    pub redundant: bool,
}

impl Default for CutLimits {
    fn default() -> Self {
        CutLimits {
            leaves: 6,
            cuts: 8,
            redundant: false,
        }
    }
}

/// The cuts of every variable of a graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutSets {
    /// The cuts of all variables, one after the other.
    cuts: Vec<Cut>,
    /// Where those of each variable end.
    ends: Vec<usize>,
}

impl CutSets {
    /// Find cuts from the inputs to the outputs. A cut of an AND is made of one of
    /// each operand. Of two cuts, one with all the leaves of the other is dropped, unless
    /// [`CutLimits::redundant`] says otherwise.
    ///
    /// `rank` gets the cuts of a node, and must put the best ones first: only
    /// [`CutLimits::cuts`] of them stay. It is called for each AND in the order of
    /// the variables, so it can use what it decided for the operands. It must not
    /// add or change cuts.
    ///
    /// The last cut of each node is the node itself. It is not ranked.
    pub fn new(view: &AigView, limits: CutLimits, mut rank: impl FnMut(u32, &mut [Cut])) -> Self {
        let most = limits.leaves.min(MAX_CUT_LEAVES);
        let mut sets = CutSets {
            cuts: vec![Cut::ZERO],
            ends: vec![1],
        };
        let ands = view.ands();
        for var in 1..view.first_and() {
            sets.push(&[], var);
        }
        let mut found: Vec<Cut> = vec![];
        for var in ands {
            let Some([a, b]) = view.fanins(var) else {
                continue;
            };
            found.clear();
            let of = |lit: AigLit| sets.of(lit.var());
            for x in of(a) {
                for y in of(b) {
                    let merged = Cut::merge((x, a.is_inverted()), (y, b.is_inverted()), most);
                    let Some(cut) = merged else { continue };
                    if limits.redundant {
                        if found.contains(&cut) {
                            continue;
                        }
                    } else if found.iter().any(|old| old.dominates(&cut)) {
                        continue;
                    } else {
                        found.retain(|old| !cut.dominates(old));
                    }
                    found.push(cut);
                }
            }
            rank(var, &mut found);
            found.truncate(limits.cuts);
            sets.push(&found, var);
        }
        sets
    }

    fn push(&mut self, cuts: &[Cut], var: u32) {
        self.cuts.extend_from_slice(cuts);
        self.cuts.push(Cut::trivial(var));
        self.ends.push(self.cuts.len());
    }

    /// The cuts of a variable, the best first, and the variable itself last. The
    /// constant has only a cut without leaves.
    pub fn of(&self, var: u32) -> &[Cut] {
        let var = var as usize;
        let start = var.checked_sub(1).and_then(|before| self.ends.get(before));
        let (start, end) = (start.copied().unwrap_or_default(), self.ends.get(var));
        end.and_then(|end| self.cuts.get(start..*end))
            .unwrap_or(&[])
    }

    /// The number of cuts of all variables together.
    pub fn count(&self) -> usize {
        self.cuts.len()
    }
}

/// An order for [`CutSets::new`] that needs no library: the lowest leaves first,
/// and then the fewest. So the best cut replaces as many levels as possible.
pub fn deepest_first(view: &AigView) -> impl FnMut(u32, &mut [Cut]) + '_ {
    |_, cuts| {
        cuts.sort_by_cached_key(|cut| {
            let levels = cut.leaves().iter().map(|leaf| view.level(*leaf));
            (levels.max().unwrap_or_default(), cut.size, cut.leaves)
        });
    }
}
