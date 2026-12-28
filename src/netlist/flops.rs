//! What each flop and clock gate of a library can be used for.

use pliron::{context::Context, result::Result};

use super::{
    attributes::{ActiveLevel, CellClass, ClockEdge, FlopOutput, PinKind},
    library::{CellDefOp, LibraryOp, area},
};
use crate::synth::TruthTable;

/// The pin that resets a flop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Async {
    /// The state that it sets.
    pub value: bool,
    pub active: ActiveLevel,
}

/// What an input pin of a flop or a clock gate has to get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    Clock,
    Reset,
    Data,
    /// The flop takes its data while the pin has this level, and keeps its state
    /// otherwise.
    Enable(bool),
    /// This level, for which the cell works as if it had no scan pins.
    Constant(bool),
}

/// A flop that a register bit can become.
#[derive(Clone)]
pub(super) struct Flop {
    pub def: CellDefOp,
    pub reset: Option<Async>,
    /// One for each input pin.
    pub roles: Vec<Role>,
    /// Which output shows the state.
    pub output: usize,
    pub area: f64,
}

impl Flop {
    pub fn has_enable(&self) -> bool {
        self.roles.iter().any(|r| matches!(r, Role::Enable(_)))
    }
}

/// The flops that take their input at the rising edge and store it, all of them with scan
/// pins or all without. Smallest first.
pub(super) fn usable_flops(ctx: &Context, library: &LibraryOp, scan: bool) -> Result<Vec<Flop>> {
    let mut flops = Vec::new();
    for def in library.cells(ctx) {
        let Some(flop) = def.flop(ctx) else {
            continue;
        };
        if def.is_dont_use(ctx) || flop.edge != ClockEdge::Rising {
            continue;
        }
        let reset = match (flop.clear, flop.preset) {
            (None, None) => None,
            (Some(pin), None) => Some((false, pin.active)),
            (None, Some(pin)) => Some((true, pin.active)),
            // The other pin would have to be tied to a level.
            (Some(_), Some(_)) => continue,
        };
        let kinds: Vec<PinKind> = def.inputs(ctx)?.into_iter().map(|p| p.kind).collect();
        let is_scan = |k: &PinKind| matches!(k, PinKind::ScanIn | PinKind::ScanEnable);
        if kinds.iter().any(is_scan) != scan {
            continue;
        }
        let output = flop.outputs.iter().position(|o| *o == FlopOutput::State);
        let table = def.truth_tables(ctx).and_then(|t| t.into_iter().next());
        let roles = table.and_then(|table| roles(&kinds, table));
        let (Some(roles), Some(output)) = (roles, output) else {
            continue;
        };
        flops.push(Flop {
            def,
            reset: reset.map(|(value, active)| Async { value, active }),
            roles,
            output,
            area: area(ctx, &def),
        });
    }
    // Of two with the same area, the first in the library stays first.
    flops.sort_by(|a, b| a.area.total_cmp(&b.area));
    Ok(flops)
}

/// What each pin has to get, so that the flop stores its data, or does so when it is
/// enabled. `next` is the next state as a function of the pins that are not for the clock
/// or a reset, and then of the state. `None` if it does anything else.
fn roles(kinds: &[PinKind], mut next: TruthTable) -> Option<Vec<Role>> {
    let sampled = |k: &PinKind| matches!(k, PinKind::Data | PinKind::ScanIn | PinKind::ScanEnable);
    let sampled: Vec<PinKind> = kinds.iter().copied().filter(sampled).collect();
    let find = |kind: PinKind| -> Vec<usize> {
        let pins = sampled.iter().enumerate();
        pins.filter(|(_, k)| **k == kind).map(|(i, _)| i).collect()
    };
    let (scan_in, scan_enable) = (find(PinKind::ScanIn), find(PinKind::ScanEnable));
    let mut level = false;
    match scan_enable.as_slice() {
        [] if scan_in.is_empty() => {}
        [pin] => {
            // The level for which the scan input makes no difference.
            let off = [false, true].into_iter().find(|level| {
                let next = next.cofactor(*pin, *level);
                !scan_in.iter().any(|i| next.depends_on(*i))
            });
            level = off?;
            next = next.cofactor(*pin, level);
        }
        _ => return None,
    }

    let (state, inputs) = (sampled.len(), next.inputs());
    let data = find(PinKind::Data);
    // The pin that enables the data, with its level.
    let enable = match data.as_slice() {
        [data] => {
            if next != TruthTable::variable(inputs, *data)? {
                return None;
            }
            None
        }
        [a, b] => {
            let holds = |data: usize, enable: usize, level: bool| {
                Some(next.cofactor(enable, level)) == TruthTable::variable(inputs, data)
                    && Some(next.cofactor(enable, !level)) == TruthTable::variable(inputs, state)
            };
            let ways = [(*a, *b), (*b, *a)].into_iter();
            let mut ways = ways.flat_map(|(d, e)| [(d, e, true), (d, e, false)]);
            let (_, enable, level) = ways.find(|(d, e, level)| holds(*d, *e, *level))?;
            Some((enable, level))
        }
        _ => return None,
    };

    let mut index = 0_usize;
    let role = |kind: &PinKind| {
        let role = match kind {
            PinKind::Clock => return Role::Clock,
            PinKind::AsyncReset | PinKind::AsyncSet => return Role::Reset,
            PinKind::ScanIn => Role::Constant(false),
            PinKind::ScanEnable => Role::Constant(level),
            _ => match enable {
                Some((pin, level)) if pin == index => Role::Enable(level),
                _ => Role::Data,
            },
        };
        index = index.saturating_add(1);
        role
    };
    let roles: Vec<Role> = kinds.iter().map(role).collect();
    Some(roles)
}

/// The first flop that resets as `wanted` says, or else the first that needs the reset
/// inverted. With or without an enable.
pub(super) fn choose(flops: &[Flop], wanted: Option<Async>, enable: bool) -> Option<&Flop> {
    let fits = |f: &&Flop| f.has_enable() == enable;
    let value = |a: Option<Async>| a.map(|a| a.value);
    let same = flops.iter().filter(fits).find(|f| f.reset == wanted);
    let mut others = flops.iter().filter(fits);
    same.or_else(|| others.find(|f| value(f.reset) == value(wanted)))
}

/// The smallest clock gate, and what each of its inputs has to get. `Role::Data` is for
/// the enable of the clock.
pub(super) fn smallest_clock_gate(
    ctx: &Context,
    library: &LibraryOp,
) -> Result<Option<(CellDefOp, Vec<Role>)>> {
    let mut best: Option<(f64, CellDefOp, Vec<Role>)> = None;
    for def in library.cells(ctx) {
        if def.is_dont_use(ctx) || def.class(ctx)? != CellClass::ClockGate {
            continue;
        }
        let role = |kind: PinKind| match kind {
            PinKind::Clock => Some(Role::Clock),
            PinKind::Data => Some(Role::Data),
            // It lets the clock through while it is high.
            PinKind::ScanEnable => Some(Role::Constant(false)),
            _ => None,
        };
        let roles = def.inputs(ctx)?.into_iter().map(|p| role(p.kind));
        let Some(roles) = roles.collect::<Option<Vec<Role>>>() else {
            continue;
        };
        if roles.iter().filter(|r| **r == Role::Data).count() != 1 {
            continue;
        }
        let area = area(ctx, &def);
        if best.as_ref().is_none_or(|(least, ..)| area < *least) {
            best = Some((area, def, roles));
        }
    }
    Ok(best.map(|(_, def, roles)| (def, roles)))
}
