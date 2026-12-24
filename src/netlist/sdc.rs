//! Writing the timing constraints of a mapped netlist (`docs/netlist_dialect.md`,
//! "Timing constraints").

use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

use pliron::{
    builtin::op_interfaces::SymbolOpInterface, context::Context, linked_list::ContainsLinkedList,
    location::Location, op::Op, operation::Operation, result::Result, value::Value, verify_err,
};

use super::{
    attributes::{CellClass, PinKind},
    cell::CellOp,
    check::{NetlistForm, check_netlist},
    library::{CellDefOp, LibraryOp},
    nets::{Net, nets, width},
};
use crate::{
    hw::{InstanceOp, ModuleOp, OutputOp},
    seq::ClockType,
};

/// The period of the clock at one port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClockPeriod {
    pub port: String,
    /// In picoseconds.
    pub period_ps: u64,
}

/// What the netlist does not say about its timing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timing {
    /// One for each port of type `!seq.clock`.
    pub clocks: Vec<ClockPeriod>,
    /// The part of each period that the logic outside of the design needs, before an
    /// input arrives and after an output leaves. Less than 100.
    pub io_delay_percent: u8,
}

/// Write the timing constraints of the top module `module`, in the SDC format,
/// for the netlist that [`write_verilog`](super::write_verilog) writes.
///
/// - Each input port of type `!seq.clock` gets a clock with the name of the port.
///   `timing` must have a period for each of them, and for nothing else.
/// - The other inputs and the outputs get a delay relative to each clock.
/// - An input that only goes to asynchronous reset and set pins, directly or
///   through logic, gets a false path. Any time is then right for the reset,
///   which includes its end: the design outside has to take care of that. An
///   input that is also ordinary logic stays timed, and the text says so.
///
/// The module must be fully mapped to `libraries` ([`NetlistForm::Mapped`]).
/// Different clocks count as synchronous to each other, which is the safe
/// assumption for paths between them.
pub fn write_sdc(
    ctx: &Context,
    module: &ModuleOp,
    libraries: &[LibraryOp],
    timing: &Timing,
) -> Result<String> {
    check_netlist(ctx, module, libraries, NetlistForm::Mapped)?;
    let loc = module.loc(ctx);
    if timing.io_delay_percent >= 100 {
        return verify_err!(
            loc,
            "an I/O delay of {}% leaves no time for the design",
            timing.io_delay_percent
        );
    }
    let ports = module.ports(ctx)?;
    let mut clocks = Vec::new();
    let mut has_data = false;
    for port in &ports.inputs {
        if !port.ty.deref(ctx).is::<ClockType>() {
            has_data = true;
            continue;
        }
        let name = port.name.as_ref();
        let mut given = timing.clocks.iter().filter(|c| c.port == name);
        let (Some(clock), None) = (given.next(), given.next()) else {
            return verify_err!(loc, "the clock port '{}' needs exactly one period", name);
        };
        if clock.period_ps == 0 {
            return verify_err!(loc, "the clock port '{}' has a period of 0", name);
        }
        clocks.push((plain(name, &loc)?, clock.period_ps));
    }
    if clocks.is_empty() {
        return verify_err!(loc, "a module without a clock port has no timing to write");
    }
    let known: HashSet<&str> = clocks.iter().map(|(name, _)| *name).collect();
    if let Some(clock) = timing.clocks.iter().find(|c| !known.contains(&*c.port)) {
        return verify_err!(loc, "there is no clock port '{}'", clock.port);
    }

    let mut lines = vec![
        format!("# Timing constraints of {}.", module.get_symbol_name(ctx)),
        "set_units -time ns".to_string(),
    ];
    for (name, period) in &clocks {
        let period = nanoseconds(*period);
        lines.push(format!(
            "create_clock -name {{{name}}} -period {period} [get_ports {{{name}}}]"
        ));
    }
    let sides = [
        ("input", has_data, "[all_inputs -no_clocks]"),
        ("output", !ports.outputs.is_empty(), "[all_outputs]"),
    ];
    for (side, _, of) in sides.into_iter().filter(|(_, exists, _)| *exists) {
        for (index, (name, period)) in clocks.iter().enumerate() {
            // Without this, each clock would replace the delay of the last one.
            let add = if index > 0 { " -add_delay" } else { "" };
            let part = u128::from(*period).saturating_mul(timing.io_delay_percent.into()) / 100;
            let delay = nanoseconds(u64::try_from(part).unwrap_or(u64::MAX));
            lines.push(format!(
                "set_{side}_delay {delay} -clock {{{name}}}{add} {of}"
            ));
        }
    }

    let uses = Uses::new(ctx, module, libraries)?;
    for (port, value) in ports
        .inputs
        .iter()
        .zip(module.get_body(ctx).deref(ctx).arguments())
    {
        let bits: Vec<Net> = (0..width(ctx, port.ty)).map(|bit| (value, bit)).collect();
        if port.ty.deref(ctx).is::<ClockType>() || !bits.iter().any(|b| uses.resets.contains(b)) {
            continue;
        }
        let name = plain(port.name.as_ref(), &loc)?;
        if bits.iter().any(|b| uses.data.contains(b)) {
            lines.push(format!(
                "# {name} is an asynchronous reset and also ordinary logic, so it is timed."
            ));
        } else {
            lines.push(format!("set_false_path -from [get_ports {{{name}}}]"));
        }
    }
    let mut text = String::new();
    for line in lines {
        // Writing to a string cannot fail.
        let _ = writeln!(text, "{line}");
    }
    Ok(text)
}

/// A period or delay in nanoseconds, exactly.
fn nanoseconds(ps: u64) -> String {
    format!("{}.{:03}", ps / 1000, ps % 1000)
}

/// `name`, if a pattern in Tcl can only mean this port. Characters such as `*`,
/// `[` and `}` have a meaning there, and tools do not agree on how to escape them.
pub(super) fn plain<'a>(name: &'a str, loc: &Location) -> Result<&'a str> {
    let first = |c: char| c.is_ascii_alphabetic() || c == '_';
    if name.starts_with(first) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Ok(name);
    }
    verify_err!(
        loc.clone(),
        "the port name {:?} cannot be used in a timing constraint",
        name
    )
}

/// What the nets are for, directly or through logic.
struct Uses {
    /// Those that go to an asynchronous pin of a flop.
    resets: HashSet<Net>,
    /// Those that go to any other pin that ends a path, or to an output.
    data: HashSet<Net>,
}

impl Uses {
    fn new(ctx: &Context, module: &ModuleOp, libraries: &[LibraryOp]) -> Result<Self> {
        let mut definitions: HashMap<_, CellDefOp> = HashMap::new();
        for library in libraries {
            for cell in library.cells(ctx) {
                let name = (library.get_symbol_name(ctx), cell.get_symbol_name(ctx));
                definitions.insert(name, cell);
            }
        }
        // The nets that each result of a combinational cell is made of.
        let mut sources: HashMap<Value, Vec<Net>> = HashMap::new();
        let (mut resets, mut data) = (Vec::new(), Vec::new());
        for op in module.get_body(ctx).deref(ctx).iter(ctx) {
            let operands: Vec<Value> = op.deref(ctx).operands().collect();
            if let Some(cell) = Operation::get_op::<CellOp>(op, ctx) {
                let reference = cell.cell(ctx)?;
                let Some(def) = definitions.get(&(reference.library, reference.cell)) else {
                    return verify_err!(cell.loc(ctx), "a cell is unknown");
                };
                if matches!(
                    def.class(ctx)?,
                    CellClass::Combinational | CellClass::Buffer
                ) {
                    let mut inputs = Vec::new();
                    for operand in operands {
                        inputs.extend(nets(ctx, operand)?);
                    }
                    for result in cell.results(ctx) {
                        sources.insert(result, inputs.clone());
                    }
                    continue;
                }
                for (pin, operand) in def.inputs(ctx)?.iter().zip(operands) {
                    match pin.kind {
                        PinKind::AsyncReset | PinKind::AsyncSet => &mut resets,
                        _ => &mut data,
                    }
                    .extend(nets(ctx, operand)?);
                }
            } else if Operation::is_op::<InstanceOp>(op, ctx)
                || Operation::is_op::<OutputOp>(op, ctx)
            {
                // What a module does with its inputs is not looked at.
                for operand in operands {
                    data.extend(nets(ctx, operand)?);
                }
            }
        }
        let cone = |mut pending: Vec<Net>| {
            let mut seen = HashSet::new();
            while let Some(net) = pending.pop() {
                if seen.insert(net) {
                    pending.extend(sources.get(&net.0).into_iter().flatten());
                }
            }
            seen
        };
        Ok(Uses {
            resets: cone(resets),
            data: cone(data),
        })
    }
}
