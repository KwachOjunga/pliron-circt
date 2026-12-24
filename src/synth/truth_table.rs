//! Truth tables: a Boolean function of a few inputs as the list of its results.
//!
//! This is plain data without a [`Context`](pliron::context::Context), for
//! mapping, where the function of a cut is compared with that of a cell.

use core::ops::Not;

/// The most inputs of a [`TruthTable`].
pub const MAX_TABLE_INPUTS: usize = 16;

/// The value of each of the first six inputs, in each row of a word.
pub(super) const INPUT_WORDS: [u64; 6] = [
    0xAAAA_AAAA_AAAA_AAAA,
    0xCCCC_CCCC_CCCC_CCCC,
    0xF0F0_F0F0_F0F0_F0F0,
    0xFF00_FF00_FF00_FF00,
    0xFFFF_0000_FFFF_0000,
    0xFFFF_FFFF_0000_0000,
];

/// A Boolean function of at most [`MAX_TABLE_INPUTS`] inputs.
///
/// Row `r` is the result when input `i` has bit `i` of `r`. The rows are the
/// bits of `words`, the lowest first. With fewer than six inputs the rows are
/// repeated to fill the only word, so equal functions have equal tables.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TruthTable {
    inputs: usize,
    words: Vec<u64>,
}

/// Where an input is: a bit of the row inside a word, or of the number of the word.
enum Place {
    /// The rows of a word where the input is 1, and how far away the same row
    /// with an input of 0 is.
    Bit(u64, u32),
    Word(usize),
}

fn place(input: usize) -> Place {
    match INPUT_WORDS.get(input) {
        Some(word) => Place::Bit(*word, power(input)),
        None => Place::Word(1_usize.wrapping_shl(shift(input.saturating_sub(6)))),
    }
}

fn shift(input: usize) -> u32 {
    u32::try_from(input).unwrap_or(u32::MAX)
}

fn power(input: usize) -> u32 {
    1_u32.wrapping_shl(shift(input))
}

/// Exchange two of the first six inputs, with `a` before `b`.
pub(super) fn swap_in_word(word: u64, a: usize, b: usize) -> u64 {
    let (Some(first), Some(second)) = (INPUT_WORDS.get(a), INPUT_WORDS.get(b)) else {
        return word;
    };
    let distance = power(b).wrapping_sub(power(a));
    let changed = (word.wrapping_shr(distance) ^ word) & first & !second;
    word ^ changed ^ changed.wrapping_shl(distance)
}

/// Invert one of the first six inputs.
pub(super) fn flip_in_word(word: u64, input: usize) -> u64 {
    let Some(ones) = INPUT_WORDS.get(input) else {
        return word;
    };
    let distance = power(input);
    (word & ones).wrapping_shr(distance) | (word & !ones).wrapping_shl(distance)
}

impl TruthTable {
    /// The constant `value`. `None` if there are too many inputs.
    pub fn constant(inputs: usize, value: bool) -> Option<Self> {
        let word = if value { u64::MAX } else { 0 };
        Self::from_words(inputs, |_| word)
    }

    /// The function that returns one input. `None` if there is no such input.
    pub fn variable(inputs: usize, input: usize) -> Option<Self> {
        if input >= inputs {
            return None;
        }
        Self::from_words(inputs, |index| match place(input) {
            Place::Bit(word, _) => word,
            Place::Word(bit) if index & bit != 0 => u64::MAX,
            Place::Word(_) => 0,
        })
    }

    /// The function with the rows `bits`. Only for at most six inputs. Bits
    /// after the last row are ignored.
    pub fn from_bits(inputs: usize, bits: u64) -> Option<Self> {
        if inputs > INPUT_WORDS.len() {
            return None;
        }
        // Repeat the rows for each input that is not there.
        let word = INPUT_WORDS
            .iter()
            .enumerate()
            .skip(inputs)
            .fold(bits, |word, (input, ones)| {
                let low = word & !ones;
                low | low.wrapping_shl(power(input))
            });
        Self::from_words(inputs, |_| word)
    }

    fn from_words(inputs: usize, word: impl Fn(usize) -> u64) -> Option<Self> {
        if inputs > MAX_TABLE_INPUTS {
            return None;
        }
        let count = 1_usize.wrapping_shl(shift(inputs.saturating_sub(6)));
        let words = (0..count).map(word).collect();
        Some(TruthTable { inputs, words })
    }

    fn word(&self, index: usize) -> u64 {
        self.words.get(index).copied().unwrap_or_default()
    }

    /// Compute each word from its index.
    fn map(&self, word: impl Fn(usize) -> u64) -> Self {
        let words = (0..self.words.len()).map(word).collect();
        let inputs = self.inputs;
        TruthTable { inputs, words }
    }

    /// The number of inputs, also those that make no difference.
    pub fn inputs(&self) -> usize {
        self.inputs
    }

    /// All rows in one word, repeated to fill it. `None` with more than six inputs.
    pub fn as_word(&self) -> Option<u64> {
        (self.inputs <= INPUT_WORDS.len()).then(|| self.word(0))
    }

    /// The result for the inputs in the bits of `row`. Higher bits are ignored.
    pub fn row(&self, row: usize) -> bool {
        let index = (row >> 6) & self.words.len().wrapping_sub(1);
        self.word(index).wrapping_shr(shift(row & 63)) & 1 == 1
    }

    /// Combine two functions of the same inputs, bit by bit. `None` if the
    /// numbers of inputs differ.
    fn with(&self, other: &Self, f: impl Fn(u64, u64) -> u64) -> Option<Self> {
        let same = self.inputs == other.inputs;
        same.then(|| self.map(|i| f(self.word(i), other.word(i))))
    }

    /// `None` if the numbers of inputs differ.
    pub fn and(&self, other: &Self) -> Option<Self> {
        self.with(other, |a, b| a & b)
    }

    /// `None` if the numbers of inputs differ.
    pub fn or(&self, other: &Self) -> Option<Self> {
        self.with(other, |a, b| a | b)
    }

    /// `None` if the numbers of inputs differ.
    pub fn xor(&self, other: &Self) -> Option<Self> {
        self.with(other, |a, b| a ^ b)
    }

    /// The function when one input always has this value. The number of inputs
    /// stays the same.
    pub fn cofactor(&self, input: usize, value: bool) -> Self {
        self.map(|index| match (place(input), value) {
            (Place::Bit(ones, distance), true) => {
                let half = self.word(index) & ones;
                half | half.wrapping_shr(distance)
            }
            (Place::Bit(ones, distance), false) => {
                let half = self.word(index) & !ones;
                half | half.wrapping_shl(distance)
            }
            _ if input >= self.inputs => self.word(index),
            (Place::Word(bit), true) => self.word(index | bit),
            (Place::Word(bit), false) => self.word(index & !bit),
        })
    }

    /// Whether the input ever makes a difference.
    pub fn depends_on(&self, input: usize) -> bool {
        self.cofactor(input, false) != self.cofactor(input, true)
    }

    /// The inputs that make a difference, in order.
    pub fn support(&self) -> Vec<usize> {
        (0..self.inputs).filter(|i| self.depends_on(*i)).collect()
    }

    /// The function with one input inverted.
    pub fn flip(&self, input: usize) -> Self {
        self.map(|index| match place(input) {
            Place::Bit(..) => flip_in_word(self.word(index), input),
            _ if input >= self.inputs => self.word(index),
            Place::Word(bit) => self.word(index ^ bit),
        })
    }

    /// The function with two inputs exchanged. Without effect if one of them is
    /// not there.
    pub fn swap(&self, a: usize, b: usize) -> Self {
        let (a, b) = (a.min(b), a.max(b));
        if a == b || b >= self.inputs {
            return self.clone();
        }
        self.map(|index| match (place(a), place(b)) {
            (Place::Bit(ones, distance), Place::Word(bit)) => {
                let (low, high) = (self.word(index & !bit), self.word(index | bit));
                if index & bit == 0 {
                    (low & !ones) | (high & !ones).wrapping_shl(distance)
                } else {
                    (high & ones) | (low & ones).wrapping_shr(distance)
                }
            }
            (Place::Word(a), Place::Word(b)) => {
                let differ = (index & a == 0) != (index & b == 0);
                self.word(if differ { index ^ a ^ b } else { index })
            }
            _ => swap_in_word(self.word(index), a, b),
        })
    }

    /// The function of only its [`support`](Self::support), which is returned too.
    pub fn without_unused(&self) -> (Self, Vec<usize>) {
        let support = self.support();
        let mut table = self.clone();
        for (to, from) in support.iter().enumerate() {
            table = table.swap(to, *from);
        }
        let words = Self::from_words(support.len(), |index| table.word(index));
        (words.unwrap_or(table), support)
    }
}

impl Not for &TruthTable {
    type Output = TruthTable;

    fn not(self) -> TruthTable {
        self.map(|index| !self.word(index))
    }
}
