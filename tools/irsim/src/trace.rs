//! Replay of a recorded trace: gate G1's comparison.
//!
//! A trace has one line per clock cycle, as the testbenches in `designs/`
//! write it:
//!
//! ```text
//! <cycle> <port>=<hex> <port>=<hex> ...
//! ```
//!
//! Inputs are the values sampled at that cycle's active edge, and outputs
//! the values just after it.

use crate::{Sim, SimError, Word};
use pliron::utils::apint::APInt;
use std::collections::HashSet;
use std::num::NonZero;

#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    #[error("trace line {line}: {message}")]
    Trace { line: usize, message: String },
    #[error(transparent)]
    Mismatch(Box<Mismatch>),
    #[error(transparent)]
    Sim(#[from] SimError),
}

/// An output whose known bits differ from the trace. Values are hexadecimal.
#[derive(Debug, thiserror::Error)]
#[error(
    "cycle {cycle}: {port} is {got} in the IR and {want} in the trace \
     (don't-care bits {unknown})\n{text}"
)]
pub struct Mismatch {
    pub cycle: String,
    pub port: String,
    pub got: String,
    pub want: String,
    pub unknown: String,
    /// The whole trace line.
    pub text: String,
}

/// What a replay compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub cycles: usize,
    /// Output values compared in full.
    pub compared: usize,
    /// Output values with at least one don't-care bit, which was skipped.
    pub partial: usize,
}

/// `text` as a hexadecimal value of exactly `width` bits.
fn parse_hex(text: &str, width: usize) -> Result<APInt, String> {
    let mut bytes = vec![0u8; text.len().div_ceil(2).max(width.div_ceil(8))];
    for (i, c) in text.chars().rev().enumerate() {
        let d = c
            .to_digit(16)
            .ok_or_else(|| format!("'{text}' is not a 2-state hexadecimal value"))?;
        bytes[i / 2] |= (d as u8) << (4 * (i % 2));
    }
    let too_big = (width..bytes.len() * 8).any(|i| bytes[i / 8] >> (i % 8) & 1 == 1);
    if text.is_empty() || too_big {
        return Err(format!("'{text}' is not a value of {width} bits"));
    }
    let width = NonZero::new(width).ok_or("zero-width port")?;
    Ok(APInt::from_u8_slice(&bytes, width))
}

/// Replay `trace` on `sim`: before each edge, apply the inputs; after it,
/// compare every output, except its don't-care bits.
///
/// `loopback` lists `(output, input)` pairs that the testbench connects.
/// Every other input, and every output, must be on every line: a port that
/// is missing from the trace is an error, not something to skip.
pub fn replay(
    sim: &mut Sim,
    trace: &str,
    loopback: &[(&str, &str)],
) -> Result<Summary, ReplayError> {
    let looped: HashSet<&str> = loopback.iter().map(|(_, i)| *i).collect();
    let inputs: Vec<String> = sim
        .inputs()
        .filter(|i| !looped.contains(i))
        .map(str::to_string)
        .collect();
    let outputs: Vec<String> = sim.outputs().map(str::to_string).collect();
    let mut summary = Summary::default();
    for (n, text) in trace.lines().enumerate() {
        let bad = |message: String| ReplayError::Trace {
            line: n + 1,
            message,
        };
        let mut fields = text.split_whitespace();
        let cycle = fields.next().ok_or_else(|| bad("empty line".into()))?;
        let mut values: Vec<(&str, &str)> = Vec::new();
        for f in fields {
            let (port, value) = f
                .split_once('=')
                .ok_or_else(|| bad(format!("'{f}' is not port=value")))?;
            let known = inputs.iter().chain(&outputs).any(|p| p == port);
            if !known || values.iter().any(|(p, _)| *p == port) {
                return Err(bad(format!("unexpected or repeated port '{port}'")));
            }
            values.push((port, value));
        }
        let value = |port: &str| {
            values
                .iter()
                .find(|(p, _)| *p == port)
                .map(|(_, v)| *v)
                .ok_or_else(|| bad(format!("port '{port}' is missing")))
        };

        for port in &inputs {
            let v = parse_hex(value(port)?, sim.input_width(port)?).map_err(bad)?;
            sim.set(port, Word::known(v))?;
        }
        connect(sim, loopback)?;
        sim.tick()?;
        connect(sim, loopback)?;

        for port in &outputs {
            let got = sim.get(port)?;
            let want = parse_hex(value(port)?, got.width()).map_err(bad)?;
            if !got.agrees_with(&want) {
                return Err(ReplayError::Mismatch(Box::new(Mismatch {
                    cycle: cycle.to_string(),
                    port: port.clone(),
                    got: got.bits().to_string_unsigned(16),
                    want: want.to_string_unsigned(16),
                    unknown: got.unknown().to_string_unsigned(16),
                    text: text.to_string(),
                })));
            }
            if got.is_known() {
                summary.compared += 1;
            } else {
                summary.partial += 1;
            }
        }
        summary.cycles += 1;
    }
    Ok(summary)
}

fn connect(sim: &mut Sim, loopback: &[(&str, &str)]) -> Result<(), SimError> {
    for (from, to) in loopback {
        let v = sim.get(from)?;
        sim.set(to, v)?;
    }
    Ok(())
}
