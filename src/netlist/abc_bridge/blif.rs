//! Reading the mapped netlist that ABC writes: the part of BLIF with `.gate`
//! lines.

use thiserror::Error;

/// Why a file could not be read. Lines count from 1.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("line {line}: {what}")]
pub(super) struct BlifError {
    pub line: usize,
    pub what: String,
}

/// An instance of a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Gate<'a> {
    pub cell: &'a str,
    /// Each connected pin, with the name of its net.
    pub pins: Vec<(&'a str, &'a str)>,
}

/// Read the gates of the only model in `text`, in order.
///
/// Its inputs and outputs are not returned, because the caller chose them. The
/// file may hold nothing but gates: a `.names` or a `.latch` would be a part of
/// the design that no cell implements.
pub(super) fn read_gates(text: &str) -> Result<Vec<Gate<'_>>, BlifError> {
    let mut gates = Vec::new();
    let mut lines = (1usize..).zip(text.lines());
    let mut ended = false;
    while let Some((line, first)) = lines.next() {
        let error = |what: String| BlifError { line, what };
        // A line that ends with a backslash goes on in the next one.
        let mut words = Vec::new();
        let mut part = first;
        loop {
            let code = part.split('#').next().unwrap_or_default().trim_end();
            let (code, more) = match code.strip_suffix('\\') {
                Some(code) => (code, true),
                None => (code, false),
            };
            words.extend(code.split_whitespace());
            if !more {
                break;
            }
            let Some((_, next)) = lines.next() else {
                return Err(error("the file ends in the middle of a line".into()));
            };
            part = next;
        }
        let mut words = words.into_iter();
        match words.next() {
            None | Some(".model" | ".inputs" | ".outputs") => {}
            Some(".end") => {
                ended = true;
                break;
            }
            Some(".gate") => {
                let cell = words.next();
                let cell = cell.ok_or_else(|| error("a .gate without a cell".into()))?;
                let pins = words
                    .map(|w| {
                        let pin = w.split_once('=');
                        pin.ok_or_else(|| error(format!("expected pin=net, found '{w}'")))
                    })
                    .collect::<Result<_, _>>()?;
                gates.push(Gate { cell, pins });
            }
            Some(other) => return Err(error(format!("'{other}' is not expected here"))),
        }
    }
    if !ended {
        let line = text.lines().count();
        let what = "the file ends without .end".into();
        return Err(BlifError { line, what });
    }
    Ok(gates)
}
