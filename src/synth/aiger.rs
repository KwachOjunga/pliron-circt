//! The binary AIGER format, version 1.9: an and-inverter graph with latches,
//! as plain data without a [`Context`](pliron::context::Context).
//!
//! `aiger_export` and `aiger_import` convert between an [`Aig`] and an
//! `hw.module`. The format is specified in "AIGER 1.9 And Beyond" (Biere,
//! Heljanko, Wieringa, 2011). Of the 1.9 sections, only the initial values of
//! latches are supported: a file with bad states, invariant constraints,
//! justice properties or fairness constraints is rejected.

use core::ops::Not;

use thiserror::Error;

/// The most inputs that a file may have. An input takes no space in the file,
/// so without a limit a short file could use up the memory.
const MAX_INPUTS: u32 = 1 << 24;

/// A variable of an [`Aig`], or its inverse.
///
/// Variable 0 is the constant 0. The inputs come next, then the latches, then
/// the ANDs, in the order they have in the [`Aig`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AigLit(u32);

impl AigLit {
    /// The constant 0.
    pub const FALSE: AigLit = AigLit(0);
    /// The constant 1.
    pub const TRUE: AigLit = AigLit(1);

    /// The variable `var`, not inverted. `None` if it is too large.
    pub fn new(var: u32) -> Option<Self> {
        var.checked_mul(2).map(AigLit)
    }

    /// The constant `value`.
    pub fn constant(value: bool) -> Self {
        AigLit(u32::from(value))
    }

    /// The variable, without the inversion.
    pub fn var(self) -> u32 {
        self.0 >> 1
    }

    /// Whether the variable is inverted.
    pub fn is_inverted(self) -> bool {
        self.0 & 1 == 1
    }

    /// The number that stands for this literal in a file.
    pub fn code(self) -> u32 {
        self.0
    }

    /// Inverted if `invert`, else the same.
    pub fn invert_if(self, invert: bool) -> Self {
        AigLit(self.0 ^ u32::from(invert))
    }
}

impl Not for AigLit {
    type Output = AigLit;

    fn not(self) -> AigLit {
        self.invert_if(true)
    }
}

/// What a latch holds before the first clock edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LatchInit {
    Zero,
    One,
    /// Either value.
    Unknown,
}

/// One bit of state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Latch {
    /// The value it takes at the clock edge.
    pub next: AigLit,
    pub init: LatchInit,
    pub name: Option<String>,
}

/// An output bit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AigOutput {
    pub lit: AigLit,
    pub name: Option<String>,
}

/// An and-inverter graph with latches, which all have the same, implicit
/// clock.
///
/// The operands of an AND must have lower variables than the AND itself, and
/// the higher literal comes first. [`AigerError::Invalid`] reports an `Aig`
/// that breaks this.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aig {
    /// The name of each input.
    pub inputs: Vec<Option<String>>,
    pub latches: Vec<Latch>,
    pub ands: Vec<[AigLit; 2]>,
    pub outputs: Vec<AigOutput>,
}

/// Why an [`Aig`] could not be read or written.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum AigerError {
    /// The bytes are not a binary AIGER file.
    #[error("byte {offset}: {what}")]
    Syntax { offset: usize, what: String },
    /// The file uses a part of the format that is not supported.
    #[error("not supported: {0}")]
    Unsupported(String),
    /// The graph itself is not valid.
    #[error("invalid graph: {0}")]
    Invalid(String),
}

fn invalid(what: impl Into<String>) -> AigerError {
    AigerError::Invalid(what.into())
}

/// `n` as a number in the file.
fn count(n: usize) -> Result<u32, AigerError> {
    u32::try_from(n).map_err(|_| invalid("too many variables"))
}

impl Aig {
    /// The variable of input `index`, which need not exist.
    pub fn input_var(&self, index: usize) -> Result<u32, AigerError> {
        count(index.saturating_add(1))
    }

    /// The variable of latch `index`, which need not exist.
    pub fn latch_var(&self, index: usize) -> Result<u32, AigerError> {
        self.input_var(self.inputs.len().saturating_add(index))
    }

    /// The variable of AND `index`, which need not exist.
    pub fn and_var(&self, index: usize) -> Result<u32, AigerError> {
        self.latch_var(self.latches.len().saturating_add(index))
    }

    /// Fail unless every literal refers to a variable that exists, and the
    /// ANDs are in order.
    pub fn check(&self) -> Result<(), AigerError> {
        let end = self.and_var(self.ands.len())?;
        // The largest literal must fit too.
        AigLit::new(end).ok_or_else(|| invalid("too many variables"))?;
        for (index, [a, b]) in self.ands.iter().enumerate() {
            let var = self.and_var(index)?;
            if a < b || a.var() >= var {
                return Err(invalid(format!(
                    "AND {index} (variable {var}) has the operands {} and {}",
                    a.code(),
                    b.code()
                )));
            }
        }
        let nexts = self.latches.iter().map(|l| l.next);
        for lit in nexts.chain(self.outputs.iter().map(|o| o.lit)) {
            if lit.var() >= end {
                return Err(invalid(format!("variable {} does not exist", lit.var())));
            }
        }
        Ok(())
    }

    /// The file for this graph, with a symbol table of the names.
    pub fn write(&self) -> Result<Vec<u8>, AigerError> {
        self.check()?;
        let mut text = format!(
            "aig {} {} {} {} {}\n",
            self.and_var(self.ands.len())?.saturating_sub(1),
            self.inputs.len(),
            self.latches.len(),
            self.outputs.len(),
            self.ands.len()
        );
        for (index, latch) in self.latches.iter().enumerate() {
            text.push_str(&latch.next.code().to_string());
            match latch.init {
                // The default, and the only value before version 1.9.
                LatchInit::Zero => {}
                LatchInit::One => text.push_str(" 1"),
                LatchInit::Unknown => {
                    let own = AigLit::new(self.latch_var(index)?);
                    let own = own.ok_or_else(|| invalid("too many variables"))?;
                    text.push_str(&format!(" {}", own.code()));
                }
            }
            text.push('\n');
        }
        for output in &self.outputs {
            text.push_str(&format!("{}\n", output.lit.code()));
        }

        let mut bytes = text.into_bytes();
        for (index, [a, b]) in self.ands.iter().enumerate() {
            let own = AigLit::new(self.and_var(index)?);
            let own = own.ok_or_else(|| invalid("too many variables"))?;
            // `check` has shown that neither is negative.
            write_delta(&mut bytes, own.code().saturating_sub(a.code()));
            write_delta(&mut bytes, a.code().saturating_sub(b.code()));
        }

        let inputs = self.inputs.iter().map(|name| ('i', name));
        let latches = self.latches.iter().map(|l| ('l', &l.name));
        let outputs = self.outputs.iter().map(|o| ('o', &o.name));
        let sections: [Vec<(char, &Option<String>)>; 3] =
            [inputs.collect(), latches.collect(), outputs.collect()];
        for section in sections {
            for (index, (kind, name)) in section.into_iter().enumerate() {
                let Some(name) = name else {
                    continue;
                };
                if name.is_empty() || name.contains('\n') {
                    return Err(invalid(format!("{name:?} cannot be a name")));
                }
                bytes.extend(format!("{kind}{index} {name}\n").into_bytes());
            }
        }
        Ok(bytes)
    }

    /// Read a binary AIGER file. Comments are ignored.
    pub fn read(bytes: &[u8]) -> Result<Aig, AigerError> {
        let mut r = Reader { bytes, offset: 0 };
        let header = r.line()?;
        let mut fields = header.split(' ');
        match fields.next() {
            Some("aig") => {}
            Some("aag") => {
                return Err(AigerError::Unsupported("the ASCII format (aag)".into()));
            }
            _ => return Err(r.error("the file must start with 'aig'")),
        }
        let numbers: Vec<u32> = fields
            .map(|f| number(f).ok_or_else(|| r.error("the header has a malformed number")))
            .collect::<Result<_, _>>()?;
        let &[max, inputs, latches, outputs, ands, ref properties @ ..] = numbers.as_slice() else {
            return Err(r.error("the header must have at least five numbers"));
        };
        if properties.iter().any(|n| *n != 0) {
            return Err(AigerError::Unsupported(
                "bad states, constraints, justice and fairness".into(),
            ));
        }
        let sum = inputs
            .checked_add(latches)
            .and_then(|n| n.checked_add(ands));
        if sum != Some(max) {
            return Err(r.error("the header must have M = I + L + A"));
        }
        if inputs > MAX_INPUTS {
            return Err(AigerError::Unsupported(format!(
                "{inputs} inputs; the most is {MAX_INPUTS}"
            )));
        }

        // Only the inputs are allocated by the number in the header. Every
        // other item takes at least one byte of the file.
        let mut aig = Aig {
            inputs: vec![None; inputs as usize],
            ..Aig::default()
        };
        for index in 0..latches as usize {
            let own = AigLit::new(aig.latch_var(index)?);
            let line = r.line()?;
            let mut fields = line.split(' ').map(number);
            let next = fields.next().flatten();
            let init = match fields.next() {
                None | Some(Some(0)) => Some(LatchInit::Zero),
                Some(Some(1)) => Some(LatchInit::One),
                Some(own_code) if own_code == own.map(AigLit::code) => Some(LatchInit::Unknown),
                Some(_) => None,
            };
            let (Some(next), Some(init), None) = (next, init, fields.next()) else {
                return Err(r.error("a latch must have a next state and an initial value"));
            };
            aig.latches.push(Latch {
                next: AigLit(next),
                init,
                name: None,
            });
        }
        for _ in 0..outputs {
            let lit = number(r.line()?).ok_or_else(|| r.error("an output must be a number"))?;
            aig.outputs.push(AigOutput {
                lit: AigLit(lit),
                name: None,
            });
        }
        for index in 0..ands as usize {
            let own = AigLit::new(aig.and_var(index)?);
            let first = own.and_then(|own| own.code().checked_sub(r.delta().ok()?));
            let second = first.and_then(|first| first.checked_sub(r.delta().ok()?));
            let (Some(first), Some(second)) = (first, second) else {
                return Err(r.error("an AND is malformed"));
            };
            aig.ands.push([AigLit(first), AigLit(second)]);
        }
        aig.check()?;
        r.symbols(&mut aig)?;
        Ok(aig)
    }
}

/// A decimal number without a sign.
fn number(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// Seven bits in each byte, lowest first. The top bit is set in all but the
/// last.
fn write_delta(bytes: &mut Vec<u8>, mut delta: u32) {
    loop {
        let low = (delta & 0x7f) as u8;
        delta >>= 7;
        if delta == 0 {
            bytes.push(low);
            return;
        }
        bytes.push(low | 0x80);
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    fn error(&self, what: impl Into<String>) -> AigerError {
        AigerError::Syntax {
            offset: self.offset,
            what: what.into(),
        }
    }

    fn rest(&self) -> &'a [u8] {
        self.bytes.get(self.offset..).unwrap_or_default()
    }

    /// The text up to the end of the line.
    fn line(&mut self) -> Result<&'a str, AigerError> {
        let rest = self.rest();
        let line = rest.split(|b| *b == b'\n').next().unwrap_or_default();
        if line.len() == rest.len() {
            return Err(self.error("the file ends in the middle of a line"));
        }
        let text = str::from_utf8(line).map_err(|_| self.error("the line is not UTF-8"))?;
        self.offset = self.offset.saturating_add(line.len()).saturating_add(1);
        Ok(text)
    }

    fn delta(&mut self) -> Result<u32, AigerError> {
        let mut delta = 0u32;
        for shift in (0..u32::BITS).step_by(7) {
            let Some(byte) = self.rest().first() else {
                return Err(self.error("the file ends in the middle of an AND"));
            };
            self.offset = self.offset.saturating_add(1);
            let low = u32::from(byte & 0x7f);
            let shifted = low << shift;
            if shifted >> shift != low {
                break;
            }
            delta |= shifted;
            if byte & 0x80 == 0 {
                return Ok(delta);
            }
        }
        Err(self.error("a number in an AND is too large"))
    }

    /// The symbol table, which ends with the file or at the comments.
    fn symbols(&mut self, aig: &mut Aig) -> Result<(), AigerError> {
        while !self.rest().is_empty() {
            let line = self.line()?;
            if line == "c" {
                break;
            }
            let entry = line.split_once(' ').and_then(|(key, name)| {
                let mut key = key.chars();
                let kind = key.next()?;
                Some((kind, number(key.as_str())? as usize, name))
            });
            let slot = entry.and_then(|(kind, index, _)| match kind {
                'i' => aig.inputs.get_mut(index),
                'l' => aig.latches.get_mut(index).map(|l| &mut l.name),
                'o' => aig.outputs.get_mut(index).map(|o| &mut o.name),
                _ => None,
            });
            match (entry, slot) {
                (Some((_, _, name)), Some(slot)) if slot.is_none() && !name.is_empty() => {
                    *slot = Some(name.to_string());
                }
                _ => return Err(self.error(format!("'{line}' is not a valid symbol"))),
            }
        }
        Ok(())
    }
}
