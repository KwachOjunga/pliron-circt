//! The timing of the cells in a Liberty file: capacitances, and tables of delay
//! by input slew and output load (the non-linear delay model, NLDM).
//!
//! This is plain data beside the `netlist.library`, not part of it. A library has
//! one description of what its cells do, but different timing for each corner.

use std::collections::BTreeMap;

use super::{
    LibertyError, error,
    syntax::{self, Group},
};

/// The timing of all cells in one corner. Times are in nanoseconds, and
/// capacitances in picofarads, whatever units the file uses.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryTiming {
    pub cells: BTreeMap<String, CellTiming>,
}

/// The signal pins of a cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellTiming {
    pub pins: BTreeMap<String, PinTiming>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PinTiming {
    /// The load that the pin is to its driver.
    pub capacitance: f64,
    /// The same for a rising and for a falling edge, which may differ a little.
    pub rise_capacitance: f64,
    pub fall_capacitance: f64,
    /// The most that an output may drive.
    pub max_capacitance: Option<f64>,
    /// The slowest slew that the pin may have.
    pub max_transition: Option<f64>,
    /// The arcs that end at this pin.
    pub arcs: Vec<TimingArc>,
}

/// How an edge at one pin causes or limits one at another.
#[derive(Clone, Debug, PartialEq)]
pub struct TimingArc {
    /// The pin where the arc starts.
    pub from: String,
    pub kind: ArcKind,
    /// `None` if the file does not say it, as for a check.
    pub sense: Option<Sense>,
    /// The values of the other inputs for which this holds. Without it, always.
    pub when: Option<String>,
    pub tables: ArcTables,
}

/// The `timing_type` of an arc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArcKind {
    Combinational,
    /// From an edge of the clock to the output of a flop.
    ClockToOutput(Edge),
    Clear,
    Preset,
    /// Checks against an edge of the clock.
    Setup(Edge),
    Hold(Edge),
    Recovery(Edge),
    Removal(Edge),
    /// Any other, by the name it has in Liberty.
    Other(String),
}

/// An edge of a clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Rising,
    Falling,
}

/// Which edge of the output an edge of the input causes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    /// The same edge.
    Positive,
    /// The opposite edge.
    Negative,
    /// Either, by the values of the other inputs.
    Both,
}

/// The tables of an arc, each for one edge at the pin where the arc ends. An edge
/// that cannot happen has none.
#[derive(Clone, Debug, PartialEq)]
pub enum ArcTables {
    Delay {
        rise: Option<Delay>,
        fall: Option<Delay>,
    },
    /// The least time between the edges, by the slew at `from` and then by the
    /// slew at the pin.
    Check {
        rise: Option<Table>,
        fall: Option<Table>,
    },
}

/// Both by the slew at the input, and then by the load at the output.
#[derive(Clone, Debug, PartialEq)]
pub struct Delay {
    pub delay: Table,
    /// The slew at the output.
    pub transition: Table,
}

/// A function of two numbers, given at the points of a grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// Increasing. An axis with one point makes no difference.
    first: Vec<f64>,
    second: Vec<f64>,
    /// One row for each point of `first`.
    rows: Vec<Vec<f64>>,
}

impl Table {
    /// The points of both axes.
    pub fn axes(&self) -> (&[f64], &[f64]) {
        (&self.first, &self.second)
    }

    /// The value at a point, by linear interpolation in both directions. Outside
    /// the grid, the nearest part of the table is continued in a straight line.
    pub fn value(&self, first: f64, second: f64) -> f64 {
        let row = |i: usize| {
            let row = self.rows.get(i);
            let at = |j: usize| row.and_then(|r| r.get(j)).copied().unwrap_or_default();
            interpolate(&self.second, second, at)
        };
        interpolate(&self.first, first, row)
    }
}

fn interpolate(axis: &[f64], x: f64, at: impl Fn(usize) -> f64) -> f64 {
    // The first point after `x`, but neither the first nor past the last.
    let after = axis.iter().position(|a| *a > x).unwrap_or(axis.len());
    let high = after.max(1).min(axis.len().saturating_sub(1));
    let low = high.saturating_sub(1);
    match (axis.get(low), axis.get(high)) {
        (Some(a), Some(b)) if high > low => {
            let part = (x - a) / (b - a);
            at(low) + part * (at(high) - at(low))
        }
        _ => at(0),
    }
}

/// Read the timing of every cell in a Liberty file.
///
/// Power, noise and wire loads are not read. A table with other variables than
/// slew and load is an error, as its values would be misunderstood.
pub fn read_timing(text: &str) -> Result<LibraryTiming, LibertyError> {
    let file = syntax::parse(text)?;
    if file.name != "library" {
        return Err(error(&file, "the file does not contain a library"));
    }
    let reader = Reader::new(&file)?;
    let mut cells = BTreeMap::new();
    for group in file.named("cell") {
        let mut cell = CellTiming::default();
        for pin in group.named("pin") {
            let timing = reader.pin(pin)?;
            for name in &pin.arguments {
                cell.pins.insert(name.to_string(), timing.clone());
            }
        }
        for name in &group.arguments {
            cells.insert(name.to_string(), cell.clone());
        }
    }
    Ok(LibraryTiming { cells })
}

/// What an axis of a table measures.
#[derive(Clone, Copy, PartialEq)]
enum Variable {
    /// The slew where the arc starts.
    Slew,
    Load,
    /// The slew where a check ends.
    OwnSlew,
}

struct Reader<'a, 'b> {
    file: &'b Group<'a>,
    /// Nanoseconds in a unit of time, and picofarads in one of capacitance.
    time: f64,
    capacitance: f64,
}

impl<'a, 'b> Reader<'a, 'b> {
    fn new(file: &'b Group<'a>) -> Result<Self, LibertyError> {
        let time = match file.value("time_unit") {
            None | Some("1ns") => 1.0,
            Some("100ps") => 0.1,
            Some("10ps") => 0.01,
            Some("1ps") => 0.001,
            Some(other) => {
                return Err(error(file, format!("the time_unit '{other}' is not known")));
            }
        };
        let capacitance = match file.list("capacitive_load_unit") {
            None => 1.0,
            Some(list) => match list.values.as_slice() {
                [size, unit] if unit.eq_ignore_ascii_case("pf") => number(size, list.line)?,
                [size, unit] if unit.eq_ignore_ascii_case("ff") => number(size, list.line)? * 0.001,
                _ => return Err(error(file, "the capacitive_load_unit is not known")),
            },
        };
        Ok(Reader {
            file,
            time,
            capacitance,
        })
    }

    /// The number in an attribute, times `unit`.
    fn attribute(&self, group: &Group, name: &str, unit: f64) -> Result<Option<f64>, LibertyError> {
        let Some(attribute) = group.attribute(name) else {
            return Ok(None);
        };
        Ok(Some(number(attribute.value, attribute.line)? * unit))
    }

    fn pin(&self, pin: &Group) -> Result<PinTiming, LibertyError> {
        let default = match pin.value("direction") {
            Some("input") => "default_input_pin_cap",
            Some("output") => "default_output_pin_cap",
            _ => "default_inout_pin_cap",
        };
        let farads = |group, name| self.attribute(group, name, self.capacitance);
        let capacitance = match farads(pin, "capacitance")? {
            Some(value) => value,
            None => farads(self.file, default)?.unwrap_or_default(),
        };
        let max_transition = match self.attribute(pin, "max_transition", self.time)? {
            Some(value) => Some(value),
            None => self.attribute(self.file, "default_max_transition", self.time)?,
        };
        let mut arcs = vec![];
        for group in pin.named("timing") {
            let Some(from) = group.value("related_pin") else {
                return Err(error(group, "the timing has no related_pin"));
            };
            let arc = self.arc(group)?;
            for from in from.split_whitespace() {
                let from = from.to_string();
                arcs.push(TimingArc {
                    from,
                    ..arc.clone()
                });
            }
        }
        Ok(PinTiming {
            capacitance,
            rise_capacitance: farads(pin, "rise_capacitance")?.unwrap_or(capacitance),
            fall_capacitance: farads(pin, "fall_capacitance")?.unwrap_or(capacitance),
            max_capacitance: farads(pin, "max_capacitance")?,
            max_transition,
            arcs,
        })
    }

    /// An arc, without the pin where it starts.
    fn arc(&self, group: &Group) -> Result<TimingArc, LibertyError> {
        let sense = match group.value("timing_sense") {
            None => None,
            Some("positive_unate") => Some(Sense::Positive),
            Some("negative_unate") => Some(Sense::Negative),
            Some("non_unate") => Some(Sense::Both),
            Some(other) => {
                let what = format!("the timing_sense '{other}' is not known");
                return Err(error(group, what));
            }
        };
        let is_check = |g: &Group| matches!(g.name, "rise_constraint" | "fall_constraint");
        let tables = if group.groups.iter().any(is_check) {
            ArcTables::Check {
                rise: self.table(group, "rise_constraint")?,
                fall: self.table(group, "fall_constraint")?,
            }
        } else {
            ArcTables::Delay {
                rise: self.delay(group, "cell_rise", "rise_transition")?,
                fall: self.delay(group, "cell_fall", "fall_transition")?,
            }
        };
        Ok(TimingArc {
            from: String::new(),
            kind: kind(group.value("timing_type").unwrap_or("combinational")),
            sense,
            when: group.value("when").map(str::to_string),
            tables,
        })
    }

    fn delay(
        &self,
        group: &Group,
        delay: &str,
        transition: &str,
    ) -> Result<Option<Delay>, LibertyError> {
        match (self.table(group, delay)?, self.table(group, transition)?) {
            (Some(delay), Some(transition)) => Ok(Some(Delay { delay, transition })),
            // A tri-state output that is let go has a delay, but no slew.
            _ => Ok(None),
        }
    }

    /// The only table with this name, in nanoseconds, with its axes in the order
    /// that [`ArcTables`] promises.
    fn table(&self, arc: &Group, name: &str) -> Result<Option<Table>, LibertyError> {
        let mut found = arc.named(name);
        let Some(group) = found.next() else {
            return Ok(None);
        };
        if found.next().is_some() {
            return Err(error(arc, format!("there are two tables '{name}'")));
        }
        let template = self.template(group)?;
        let mut axes = vec![];
        for (variable, index) in [("variable_1", "index_1"), ("variable_2", "index_2")] {
            let Some(variable) = template.and_then(|t| t.value(variable)) else {
                break;
            };
            let variable = match variable {
                "input_net_transition" | "related_pin_transition" => Variable::Slew,
                "total_output_net_capacitance" => Variable::Load,
                "constrained_pin_transition" => Variable::OwnSlew,
                other => {
                    let what = format!("a table by '{other}' is not supported");
                    return Err(error(group, what));
                }
            };
            let unit = match variable {
                Variable::Load => self.capacitance,
                Variable::Slew | Variable::OwnSlew => self.time,
            };
            let list = group.list(index);
            let Some(list) = list.or_else(|| template.and_then(|t| t.list(index))) else {
                return Err(error(group, format!("the table has no {index}")));
            };
            let mut points = numbers(&list.values, list.line, unit)?;
            if points.is_empty() || !points.is_sorted_by(|a, b| a < b) {
                return Err(error(group, format!("the {index} does not increase")));
            }
            points.shrink_to_fit();
            axes.push((variable, points));
        }
        if template.is_some_and(|t| t.value("variable_3").is_some()) {
            return Err(error(
                group,
                "a table with three variables is not supported",
            ));
        }
        self.values(group, axes).map(Some)
    }

    /// The template of a table. A `scalar` has none: it is one number.
    fn template(&self, table: &Group) -> Result<Option<&'b Group<'a>>, LibertyError> {
        let name = table.arguments.first().copied().unwrap_or("scalar");
        let mut all = self.file.named("lu_table_template");
        let template = all.find(|t| t.arguments.first() == Some(&name));
        if template.is_none() && name != "scalar" {
            return Err(error(table, format!("there is no table template '{name}'")));
        }
        Ok(template)
    }

    fn values(
        &self,
        group: &Group,
        axes: Vec<(Variable, Vec<f64>)>,
    ) -> Result<Table, LibertyError> {
        let Some(list) = group.list("values") else {
            return Err(error(group, "the table has no values"));
        };
        let values = numbers(&list.values, list.line, self.time)?;
        let mut axes = axes.into_iter();
        let (one, two) = (axes.next(), axes.next());
        let none = || (Variable::Load, vec![0.0]);
        let ((variable, first), (other, second)) =
            (one.unwrap_or_else(none), two.unwrap_or_else(none));
        let expected = first.len().saturating_mul(second.len());
        if values.len() != expected {
            let what = format!("the table has {} values, not {expected}", values.len());
            return Err(error(group, what));
        }
        let rows: Vec<Vec<f64>> = values.chunks(second.len()).map(<[f64]>::to_vec).collect();
        let table = Table {
            first,
            second,
            rows,
        };
        match (variable, other) {
            (Variable::Slew, Variable::Load | Variable::OwnSlew) => Ok(table),
            (Variable::Load | Variable::OwnSlew, Variable::Slew) => Ok(table.transposed()),
            // One axis, which is the second one, or a scalar.
            (Variable::Load | Variable::OwnSlew, Variable::Load) if table.second.len() == 1 => {
                Ok(table.transposed())
            }
            _ => Err(error(group, "the table has the same variable twice")),
        }
    }
}

impl Table {
    fn transposed(self) -> Self {
        let columns = 0..self.second.len();
        let column = |j: usize| self.rows.iter().filter_map(|r| r.get(j).copied()).collect();
        Table {
            rows: columns.map(column).collect(),
            first: self.second,
            second: self.first,
        }
    }
}

fn kind(timing_type: &str) -> ArcKind {
    use Edge::{Falling, Rising};
    match timing_type {
        "combinational" => ArcKind::Combinational,
        "rising_edge" => ArcKind::ClockToOutput(Rising),
        "falling_edge" => ArcKind::ClockToOutput(Falling),
        "clear" => ArcKind::Clear,
        "preset" => ArcKind::Preset,
        "setup_rising" => ArcKind::Setup(Rising),
        "setup_falling" => ArcKind::Setup(Falling),
        "hold_rising" => ArcKind::Hold(Rising),
        "hold_falling" => ArcKind::Hold(Falling),
        "recovery_rising" => ArcKind::Recovery(Rising),
        "recovery_falling" => ArcKind::Recovery(Falling),
        "removal_rising" => ArcKind::Removal(Rising),
        "removal_falling" => ArcKind::Removal(Falling),
        other => ArcKind::Other(other.to_string()),
    }
}

fn number(text: &str, line: usize) -> Result<f64, LibertyError> {
    let value = text.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    value.ok_or_else(|| LibertyError {
        line,
        what: format!("'{text}' is not a number"),
    })
}

/// The numbers in the strings of a list, times `unit`.
fn numbers(texts: &[&str], line: usize, unit: f64) -> Result<Vec<f64>, LibertyError> {
    let words = texts
        .iter()
        .flat_map(|t| t.split([',', ' ', '\t', '\n', '\\']));
    let words = words.filter(|w| !w.trim().is_empty());
    words.map(|w| Ok(number(w, line)? * unit)).collect()
}
