//! Reads the cells of a Liberty file into a `netlist.library`.
//!
//! Only what says what a cell is: its pins, its function or state, `area` and
//! `dont_use`. [`read_timing`] reads the delays, which are not part of the IR.

mod function;
mod syntax;
#[cfg(test)]
mod tests;
mod timing;
#[cfg(test)]
mod timing_tests;

use pliron::{
    basic_block::BasicBlock,
    builtin::attributes::{BoolAttr, FPDoubleAttr},
    context::{Context, Ptr},
    identifier::Identifier,
    op::{Op, verify_op},
    printable::Printable,
    value::Value,
};
use thiserror::Error;

pub use self::timing::{
    ArcKind, ArcTables, CellTiming, Delay, Edge, LibraryTiming, PinTiming, Sense, Table, TimingArc,
    read_timing,
};
use self::{
    function::{Builder, Expr, Signal},
    syntax::Group,
};
use super::{
    ActiveLevel, AsyncPin, CellClass, CellDefOp, ClockEdge, FlopAttr, FlopOutput, LibraryOp, Pin,
    PinDirection, PinKind, YieldOp,
};

/// Why a Liberty file cannot be read.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("line {line}: {what}")]
pub struct LibertyError {
    /// The line in the file, from 1.
    pub line: usize,
    pub what: String,
}

/// The cells of a Liberty file.
pub struct Liberty {
    pub library: LibraryOp,
    /// The cells that became black boxes.
    pub black_boxes: Vec<BlackBox>,
}

/// A cell that does something that `netlist.cell_def` cannot describe, such as
/// a high-impedance output. It has its pins, and class macro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlackBox {
    pub cell: String,
    pub reason: String,
}

/// Read a Liberty file into a new library called `name`.
///
/// The library of a file is usually named after a corner, so its name is not
/// used. The caller sets `liberty_files`, as this function sees only the text.
///
/// A cell that uses something not supported in its *behaviour* becomes a black
/// box, and is reported. Something that would make the *pins* of a cell wrong,
/// such as a bus, is an error.
pub fn read_liberty(
    ctx: &mut Context,
    name: Identifier,
    text: &str,
) -> Result<Liberty, LibertyError> {
    let file = syntax::parse(text)?;
    if file.name != "library" {
        return Err(error(&file, "the file does not contain a library"));
    }
    let library = LibraryOp::new(ctx, name);
    if let Some(corner) = file.value("default_operating_conditions") {
        library.set_attr_default_corner(ctx, corner.to_string().into());
    }
    let mut black_boxes = vec![];
    let mut names = std::collections::HashSet::new();
    for group in file.named("cell") {
        let [cell] = group.arguments.as_slice() else {
            return Err(error(group, "a cell must have one name"));
        };
        if !names.insert(*cell) {
            return Err(error(group, format!("there are two cells named '{cell}'")));
        }
        let (def, reason) = read_cell(ctx, group, cell)?;
        library.add(ctx, &def);
        if let Some(reason) = reason {
            black_boxes.push(BlackBox {
                cell: cell.to_string(),
                reason,
            });
        }
    }
    Ok(Liberty {
        library,
        black_boxes,
    })
}

fn error(group: &Group, what: impl Into<String>) -> LibertyError {
    LibertyError {
        line: group.line,
        what: what.into(),
    }
}

/// What a cell does.
enum Behaviour {
    /// Nothing but its class is described.
    Class(CellClass),
    /// The class, and the function of each output.
    Function(CellClass, Vec<Expr>),
    /// The names of the state and of its inverse, the next state, and the rest.
    Flop([String; 2], Expr, FlopAttr),
}

/// A pin, with the group that describes it.
type SignalPin<'a, 'b> = (Pin, &'b Group<'a>);

/// Read a cell. The second result is why it is a black box, if it is one.
fn read_cell(
    ctx: &mut Context,
    group: &Group,
    cell: &str,
) -> Result<(CellDefOp, Option<String>), LibertyError> {
    let name = Identifier::try_from(cell);
    let name = name.map_err(|_| error(group, format!("'{cell}' cannot be the name of a cell")))?;
    let mut pins = read_pins(group)?;
    // The kinds that `behaviour` finds are only valid for the class it returns.
    let plain = pins.clone();
    let (behaviour, reason) = match behaviour(group, &mut pins)? {
        Ok(behaviour) => (behaviour, None),
        Err(reason) => {
            pins = plain;
            (Behaviour::Class(CellClass::Macro), Some(reason))
        }
    };

    let supplies = read_supplies(group)?;
    let inputs: Vec<Pin> = pins
        .iter()
        .map(|(pin, _)| pin.clone())
        .filter(|p| p.direction == PinDirection::Input)
        .collect();
    let all: Vec<Pin> = pins.into_iter().map(|(p, _)| p).chain(supplies).collect();
    let class = match &behaviour {
        Behaviour::Class(class) | Behaviour::Function(class, _) => *class,
        Behaviour::Flop(..) => CellClass::Flop,
    };
    let def = CellDefOp::new(ctx, name, class, all);
    if let Some(block) = def.function(ctx) {
        let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
        let sampled = |p: &&Pin| {
            matches!(
                p.kind,
                PinKind::Data | PinKind::ScanIn | PinKind::ScanEnable
            )
        };
        let mut names: Vec<(String, Signal)> = inputs
            .iter()
            .filter(sampled)
            .zip(&arguments)
            .map(|(p, v)| (String::from(p.name.clone()), Signal::Literal(*v, false)))
            .collect();
        let expressions = match behaviour {
            Behaviour::Class(_) => vec![],
            Behaviour::Function(_, outputs) => outputs,
            Behaviour::Flop([state, inverse], next, flop) => {
                if let Some(value) = arguments.last() {
                    names.push((state, Signal::Literal(*value, false)));
                    names.push((inverse, Signal::Literal(*value, true)));
                }
                def.set_attr_flop(ctx, flop);
                vec![next]
            }
        };
        fill(ctx, block, names, &expressions).map_err(|e| error(group, e))?;
    }

    if let Some(area) = group.attribute("area") {
        let value: f64 = area.value.parse().map_err(|_| LibertyError {
            line: area.line,
            what: format!("the area '{}' is not a number", area.value),
        })?;
        def.set_attr_area(ctx, FPDoubleAttr::from(value));
    }
    if group.is_true("dont_use") {
        def.set_attr_dont_use(ctx, BoolAttr::new(true));
    }
    verify_op(&def, ctx).map_err(|e| {
        let what = e.disp(ctx).to_string();
        error(group, format!("cell '{cell}' is not valid: {what}"))
    })?;
    Ok((def, reason))
}

/// Fill the function of a cell, which yields `expressions`.
fn fill(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    names: Vec<(String, Signal)>,
    expressions: &[Expr],
) -> Result<(), String> {
    let mut builder = Builder { ctx, block, names };
    let values: Result<Vec<Value>, String> = expressions.iter().map(|e| builder.build(e)).collect();
    let end = YieldOp::new(ctx, values?);
    end.get_operation().insert_at_back(block, ctx);
    Ok(())
}

/// The signal pins. A clock pin has that kind if the file says so.
fn read_pins<'a, 'b>(cell: &'b Group<'a>) -> Result<Vec<SignalPin<'a, 'b>>, LibertyError> {
    if let Some(bus) = cell
        .groups
        .iter()
        .find(|g| matches!(g.name, "bus" | "bundle"))
    {
        return Err(error(
            bus,
            format!("a {} of pins is not supported", bus.name),
        ));
    }
    let mut pins: Vec<SignalPin> = vec![];
    for group in cell.named("pin") {
        let direction = match group.value("direction") {
            Some("input") => PinDirection::Input,
            Some("output") => PinDirection::Output,
            Some("inout") => PinDirection::Inout,
            // A name for a state inside the cell, not a pin.
            Some("internal") => continue,
            Some(other) => {
                return Err(error(
                    group,
                    format!("the direction '{other}' is not known"),
                ));
            }
            None => return Err(error(group, "a pin has no direction")),
        };
        let clock = group.is_true("clock") && direction == PinDirection::Input;
        let kind = if clock { PinKind::Clock } else { PinKind::Data };
        if group.arguments.is_empty() {
            return Err(error(group, "a pin has no name"));
        }
        for name in &group.arguments {
            pins.push((Pin::new(name, direction, kind), group));
        }
    }
    Ok(pins)
}

/// The supply pins. A well is on the supply that biases it.
fn read_supplies(cell: &Group) -> Result<Vec<Pin>, LibertyError> {
    let mut pins = vec![];
    for group in cell.named("pg_pin") {
        let kind = match group.value("pg_type") {
            Some("primary_power" | "backup_power" | "internal_power" | "nwell" | "deepnwell") => {
                PinKind::Power
            }
            Some(
                "primary_ground" | "backup_ground" | "internal_ground" | "pwell" | "deeppwell",
            ) => PinKind::Ground,
            other => {
                let other = other.unwrap_or_default();
                return Err(error(group, format!("the pg_type '{other}' is not known")));
            }
        };
        for name in &group.arguments {
            pins.push(Pin::new(name, PinDirection::Inout, kind));
        }
    }
    Ok(pins)
}

/// Parse the expression of an attribute.
fn expression(group: &Group, name: &str) -> Result<Option<Expr>, LibertyError> {
    let Some(attribute) = group.attribute(name) else {
        return Ok(None);
    };
    let expr = Expr::parse(attribute.value).map_err(|what| LibertyError {
        line: attribute.line,
        what,
    })?;
    Ok(Some(expr))
}

/// Find out what the cell does, and set the kinds of its pins. The inner error
/// is why it has to be a black box.
fn behaviour(
    cell: &Group,
    pins: &mut [SignalPin],
) -> Result<Result<Behaviour, String>, LibertyError> {
    let black_box = |reason: &str| Ok(Err(reason.to_string()));
    let direction = |d| move |(p, _): &&SignalPin| p.direction == d;
    let outputs: Vec<&Group> = pins
        .iter()
        .filter(direction(PinDirection::Output))
        .map(|(_, g)| *g)
        .collect();
    let mut functions = vec![];
    for output in &outputs {
        functions.push(expression(output, "function")?);
    }
    if pins.iter().any(|(p, _)| p.direction == PinDirection::Inout) {
        return black_box("it has a bidirectional pin");
    }
    if outputs.iter().any(|o| o.attribute("three_state").is_some()) {
        return black_box("an output can be high-impedance");
    }

    if let Some(kind) = cell.value("clock_gating_integrated_cell") {
        // The others are transparent while the clock is high, or have no latch.
        if !kind.starts_with("latch_posedge") {
            return black_box(&format!("a clock gate of type '{kind}' is not supported"));
        }
        return Ok(clock_gate(pins));
    }
    let state: Vec<&Group> = cell
        .groups
        .iter()
        .filter(|g| {
            matches!(
                g.name,
                "ff" | "latch" | "ff_bank" | "latch_bank" | "statetable"
            )
        })
        .collect();
    match state.as_slice() {
        [] => {}
        [group] if group.name == "ff" => return flop(cell, group, pins, functions),
        [group] if group.name == "latch" => return latch(group, pins),
        [group] => return black_box(&format!("a {} is not supported", group.name)),
        _ => return black_box("it has more than one state"),
    }

    if outputs.is_empty() {
        return Ok(Ok(Behaviour::Class(CellClass::PhysicalOnly)));
    }
    let Some(functions) = functions.into_iter().collect::<Option<Vec<Expr>>>() else {
        return black_box("an output has no function");
    };
    let inputs: Vec<&Pin> = pins
        .iter()
        .filter(direction(PinDirection::Input))
        .map(|(p, _)| p)
        .collect();
    if inputs.iter().any(|p| p.kind == PinKind::Clock) {
        return black_box("it has a clock, but no state");
    }
    let known = |name: &str| inputs.iter().any(|p| p.name.as_ref() == name);
    if let Some(name) = functions.iter().find_map(|f| f.unknown_name(&known)) {
        return black_box(&format!("a function uses '{name}', which is not an input"));
    }
    let class = match (inputs.as_slice(), functions.as_slice()) {
        ([], _) => CellClass::Tie,
        ([_], [Expr::Name(_)]) => CellClass::Buffer,
        _ => CellClass::Combinational,
    };
    Ok(Ok(Behaviour::Function(class, functions)))
}

fn set_kind(pins: &mut [SignalPin], name: &str, kind: PinKind) -> bool {
    let pin = pins
        .iter_mut()
        .find(|(p, _)| p.name.as_ref() == name && p.direction == PinDirection::Input);
    pin.map(|(p, _)| p.kind = kind).is_some()
}

fn clock_gate(pins: &mut [SignalPin]) -> Result<Behaviour, String> {
    let mut outputs = 0_usize;
    let mut clocks = 0_usize;
    for (pin, group) in pins {
        let is_input = pin.direction == PinDirection::Input;
        pin.kind = if group.is_true("clock_gate_out_pin") {
            PinKind::Clock
        } else if is_input && group.is_true("clock_gate_clock_pin") {
            clocks = clocks.saturating_add(1);
            PinKind::Clock
        } else if is_input && group.is_true("clock_gate_test_pin") {
            PinKind::ScanEnable
        } else {
            PinKind::Data
        };
        if !is_input {
            outputs = outputs.saturating_add(1);
            if pin.kind != PinKind::Clock {
                return Err("a clock gate has an output that is not the clock".into());
            }
        }
    }
    if (clocks, outputs) != (1, 1) {
        return Err("a clock gate must have one clock and one output".into());
    }
    Ok(Behaviour::Class(CellClass::ClockGate))
}

/// The pin in an attribute that must be a pin or its inverse, and whether it is
/// inverted. The pin gets this kind.
fn control(
    group: &Group,
    name: &str,
    kind: PinKind,
    pins: &mut [SignalPin],
) -> Result<Result<Option<(String, bool)>, String>, LibertyError> {
    let Some(expr) = expression(group, name)? else {
        return Ok(Ok(None));
    };
    Ok(match expr.literal() {
        Some((pin, inverted)) if set_kind(pins, pin, kind) => Ok(Some((pin.to_string(), inverted))),
        _ => Err(format!("its {name} is not an input pin or its inverse")),
    })
}

/// Return the black-box reason from a function with two layers of errors.
macro_rules! known {
    ($result:expr) => {
        match $result {
            Ok(value) => value,
            Err(reason) => return Ok(Err(reason)),
        }
    };
}

/// Clear or preset: the pin and its active level.
fn asynchronous(
    group: &Group,
    name: &str,
    kind: PinKind,
    pins: &mut [SignalPin],
) -> Result<Result<Option<AsyncPin>, String>, LibertyError> {
    let pin = known!(control(group, name, kind, pins)?);
    Ok(Ok(pin.map(|(pin, inverted)| AsyncPin {
        pin: pin.into(),
        active: if inverted {
            ActiveLevel::Low
        } else {
            ActiveLevel::High
        },
    })))
}

/// Mark the clock and the asynchronous pins. No other pin may keep such a kind.
fn latch(group: &Group, pins: &mut [SignalPin]) -> Result<Result<Behaviour, String>, LibertyError> {
    pins.iter_mut().for_each(|(p, _)| p.kind = PinKind::Data);
    known!(asynchronous(group, "clear", PinKind::AsyncReset, pins)?);
    known!(asynchronous(group, "preset", PinKind::AsyncSet, pins)?);
    if known!(control(group, "enable", PinKind::Clock, pins)?).is_none() {
        return Ok(Err("the latch has no enable".into()));
    }
    if !pins
        .iter()
        .any(|(p, _)| p.direction == PinDirection::Output)
    {
        return Ok(Err("the latch has no output".into()));
    }
    Ok(Ok(Behaviour::Class(CellClass::Latch)))
}

fn flop(
    cell: &Group,
    group: &Group,
    pins: &mut [SignalPin],
    functions: Vec<Option<Expr>>,
) -> Result<Result<Behaviour, String>, LibertyError> {
    let [state, inverse] = group.arguments.as_slice() else {
        return Err(error(group, "an ff must name its state and the inverse"));
    };
    for (pin, description) in pins.iter_mut() {
        pin.kind = scan_kind(cell, pin, description);
    }
    let clear = known!(asynchronous(group, "clear", PinKind::AsyncReset, pins)?);
    let preset = known!(asynchronous(group, "preset", PinKind::AsyncSet, pins)?);
    if group.attribute("clocked_on_also").is_some() {
        return Ok(Err("the flop has two clocks".into()));
    }
    let Some((clock, falling)) = known!(control(group, "clocked_on", PinKind::Clock, pins)?) else {
        return Ok(Err("the flop has no clock".into()));
    };
    let Some(next) = expression(group, "next_state")? else {
        return Ok(Err("the flop has no next state".into()));
    };

    let mut outputs = vec![];
    for function in &functions {
        let shown = function.as_ref().and_then(Expr::literal);
        outputs.push(match shown {
            Some((name, inverted)) if name == *state || name == *inverse => {
                if (name == *inverse) == inverted {
                    FlopOutput::State
                } else {
                    FlopOutput::Inverse
                }
            }
            _ => return Ok(Err("an output of the flop is not its state".into())),
        });
    }
    if outputs.is_empty() {
        return Ok(Err("the flop has no output".into()));
    }
    let sampled = |name: &str| {
        let acts = [clear.as_ref(), preset.as_ref()];
        let acts = acts.into_iter().flatten().any(|a| a.pin.as_ref() == name);
        let is_input =
            |(p, _): &SignalPin| p.name.as_ref() == name && p.direction == PinDirection::Input;
        name == *state || name == *inverse || (!acts && name != clock && pins.iter().any(is_input))
    };
    if let Some(name) = next.unknown_name(&sampled) {
        let reason = format!("its next state uses '{name}', which is not a data input");
        return Ok(Err(reason));
    }
    let flop = FlopAttr {
        edge: if falling {
            ClockEdge::Falling
        } else {
            ClockEdge::Rising
        },
        clear,
        preset,
        outputs,
    };
    let names = [state.to_string(), inverse.to_string()];
    Ok(Ok(Behaviour::Flop(names, next, flop)))
}

/// Whether a pin of a flop is for scan, which either the pin says itself or the
/// description of the cell in test mode.
fn scan_kind(cell: &Group, pin: &Pin, description: &Group) -> PinKind {
    let in_test = cell
        .named("test_cell")
        .flat_map(|t| t.named("pin"))
        .filter(|p| p.arguments.contains(&pin.name.as_ref()))
        .find_map(|p| p.value("signal_type"));
    match (description.value("nextstate_type"), in_test) {
        _ if pin.direction != PinDirection::Input => PinKind::Data,
        (Some("scan_in"), _) | (_, Some("test_scan_in")) => PinKind::ScanIn,
        (Some("scan_enable"), _) | (_, Some("test_scan_enable")) => PinKind::ScanEnable,
        _ => PinKind::Data,
    }
}
