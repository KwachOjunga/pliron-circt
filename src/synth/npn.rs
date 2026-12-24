//! NPN classes: functions that differ only in the order of the inputs, and in
//! which inputs and whether the output are inverted.
//!
//! A cell can implement a function of its class if inverters are free. So a
//! mapper finds the cells for a function by the one function that stands for
//! the class.

use super::truth_table::{TruthTable, flip_in_word, swap_in_word};

/// The most inputs for which [`canonical`](NpnClass::of) works.
pub const MAX_NPN_INPUTS: usize = 6;

/// The function that stands for an NPN class: the one with the smallest word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NpnClass {
    inputs: usize,
    word: u64,
}

/// How a function becomes the one that stands for its class.
///
/// If `c` is that function and `f` the other, `c(x)` is `f(y)`, inverted if
/// `output_inverted`. Input `order[i]` of `f` has the value `x[i]`, inverted if
/// bit `i` of `inverted` is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NpnTransform {
    inputs: usize,
    order: [usize; MAX_NPN_INPUTS],
    inverted: u8,
    output_inverted: bool,
}

/// How to connect one function so that it computes another of the same class.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Connection {
    /// For each input, the input of the other function that drives it, and
    /// whether an inverter is between them.
    pub inputs: Vec<(usize, bool)>,
    /// Whether the output needs an inverter.
    pub output_inverted: bool,
}

impl NpnTransform {
    fn identity(inputs: usize) -> Self {
        NpnTransform {
            inputs,
            order: [0, 1, 2, 3, 4, 5],
            inverted: 0,
            output_inverted: false,
        }
    }

    fn flip(&mut self, input: usize) {
        self.inverted ^= bit(input);
    }

    /// Exchange an input with the next one.
    fn swap_next(&mut self, input: usize) {
        let next = input.saturating_add(1);
        self.order.swap(input, next);
        if (self.inverted & bit(input) == 0) != (self.inverted & bit(next) == 0) {
            self.inverted ^= bit(input) | bit(next);
        }
    }

    /// The way back, from the function that stands for the class.
    fn inverse(&self) -> Self {
        let mut back = NpnTransform {
            inverted: 0,
            ..*self
        };
        for (i, to) in self.order.iter().enumerate() {
            if let Some(from) = back.order.get_mut(*to) {
                *from = i;
            }
            if self.inverted & bit(i) != 0 {
                back.inverted |= bit(*to);
            }
        }
        back
    }

    /// How to connect the function `gate` belongs to, so that it computes the
    /// one `self` belongs to. Both must be of the same class.
    pub fn connect(&self, gate: &NpnTransform) -> Connection {
        let mut inputs = vec![(0, false); gate.inputs];
        let pairs = gate.order.iter().zip(self.order).take(gate.inputs);
        for (i, (to, from)) in pairs.enumerate() {
            if let Some(input) = inputs.get_mut(*to) {
                *input = (from, (self.inverted ^ gate.inverted) & bit(i) != 0);
            }
        }
        Connection {
            inputs,
            output_inverted: self.output_inverted != gate.output_inverted,
        }
    }
}

fn bit(input: usize) -> u8 {
    1_u8.wrapping_shl(u32::try_from(input).unwrap_or_default())
}

impl NpnClass {
    /// The class of a function, and how the function becomes the one that stands
    /// for it. `None` with more than [`MAX_NPN_INPUTS`] inputs.
    ///
    /// It tries every order and every inversion, one swap or inversion after the
    /// other. For six inputs that is 46080 steps.
    pub fn of(function: &TruthTable) -> Option<(Self, NpnTransform)> {
        let inputs = function.inputs();
        let word = function.as_word()?;
        let (mut least, mut best) = (word, NpnTransform::identity(inputs));
        walk(inputs, word, |word, transform| {
            if word < least {
                (least, best) = (word, transform);
            }
        });
        let class = NpnClass {
            inputs,
            word: least,
        };
        Some((class, best))
    }

    /// Call `visit` with every function of the class, as the word of a
    /// [`TruthTable`], and with how that function becomes the one that stands for the
    /// class. A symmetrical function comes more than once.
    pub(crate) fn members(&self, mut visit: impl FnMut(u64, NpnTransform)) {
        walk(self.inputs, self.word, |word, transform| {
            visit(word, transform.inverse());
        });
    }

    /// The number of inputs of the functions.
    pub fn inputs(&self) -> usize {
        self.inputs
    }

    /// The function that stands for the class.
    pub fn function(&self) -> Option<TruthTable> {
        TruthTable::from_bits(self.inputs, self.word)
    }
}

/// Call `visit` with each function that `word` can become, and how.
fn walk(inputs: usize, mut word: u64, mut visit: impl FnMut(u64, NpnTransform)) {
    let mut now = NpnTransform::identity(inputs);
    let flips = inversions(inputs);
    let swaps = orders(inputs);
    for swap in swaps.iter().map(|s| Some(*s)).chain([None]) {
        for flip in core::iter::once(None).chain(flips.iter().map(|f| Some(*f))) {
            if let Some(input) = flip {
                word = flip_in_word(word, input);
                now.flip(input);
            }
            visit(word, now);
            let output_inverted = true;
            visit(
                !word,
                NpnTransform {
                    output_inverted,
                    ..now
                },
            );
        }
        if let Some(input) = swap {
            word = swap_in_word(word, input, input.saturating_add(1));
            now.swap_next(input);
        }
    }
}

/// The input to invert at each step, so that every combination of inverted
/// inputs comes once (a Gray code).
fn inversions(inputs: usize) -> Vec<usize> {
    let mut steps = vec![];
    for input in 0..inputs {
        let before = steps.clone();
        steps.push(input);
        steps.extend(before);
    }
    steps
}

/// The input to exchange with the next one at each step, so that every order
/// comes once. The last input goes down through all the others, then these
/// take one step, then it goes up, and so on.
fn orders(inputs: usize) -> Vec<usize> {
    let mut steps: Vec<usize> = vec![];
    for last in 1..inputs {
        let mut all = vec![];
        let mut down = true;
        for step in steps.into_iter().map(Some).chain([None]) {
            if down {
                all.extend((0..last).rev());
            } else {
                all.extend(0..last);
            }
            // When the last input is at the bottom, the others are one higher.
            all.extend(step.map(|s| s.saturating_add(usize::from(down))));
            down = !down;
        }
        steps = all;
    }
    steps
}
