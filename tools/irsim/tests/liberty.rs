//! Reads the Liberty files of the pinned `sky130_fd_sc_hd` (`make tools`).
//!
//! Every cell of the three corners must load. The function of each cell is
//! compared with the `function` strings of the file, for every input. To be
//! independent of the reader, this test finds the strings itself, by the layout
//! of these files, and evaluates them on numbers with a stack of operators.
//!
//! The typical corner is also used to find every combinational cell by its own
//! function, and the three corners to read all delays.
//!
//! With `REQUIRE_TOOLS=1` the test fails when the library is missing. By
//! default it is skipped, with a message.

mod common;

use std::collections::{BTreeMap, HashMap};

use common::tools::liberty_files;
use pliron::{
    builtin::op_interfaces::SymbolOpInterface, context::Context, linked_list::ContainsLinkedList,
    op::verify_op, operation::Operation, value::Value,
};
use pliron_circt::{
    hw::ConstantOp,
    netlist::{
        ArcTables, CellClass, CellDefOp, FlopOutput, GateSet, Skipped, read_liberty, read_timing,
    },
    synth::AndInvOp,
};

/// What the text of a file says about a cell.
#[derive(Default)]
struct Source {
    inputs: Vec<String>,
    /// The name and the function of each output.
    outputs: Vec<(String, Option<String>)>,
    next_state: Option<String>,
}

/// Find the cells by the indentation of the file: cells at 4 spaces, their
/// groups at 8, and what those hold at 12.
fn scan(text: &str) -> BTreeMap<String, Source> {
    let quoted = |line: &str| line.split('"').nth(1).unwrap_or_default().to_string();
    let mut cells: BTreeMap<String, Source> = BTreeMap::new();
    let (mut cell, mut pin) = (String::new(), None);
    for line in text.lines() {
        let depth = line.len() - line.trim_start().len();
        let word = line.trim_start().split([' ', '(']).next().unwrap();
        match (depth, word) {
            (4, "cell") => cell = quoted(line),
            (8, "pin") => pin = Some((quoted(line), None, None)),
            (8, "ff") => pin = None,
            (12, "direction") => {
                if let Some(pin) = &mut pin {
                    pin.1 = Some(quoted(line));
                }
            }
            (12, "function") => {
                if let Some(pin) = &mut pin {
                    pin.2 = Some(quoted(line));
                }
            }
            (12, "next_state") => {
                cells.entry(cell.clone()).or_default().next_state = Some(quoted(line));
            }
            (8, "}") => {
                let source = cells.entry(cell.clone()).or_default();
                match pin.take() {
                    Some((name, Some(d), _)) if d == "input" => source.inputs.push(name),
                    Some((name, Some(d), f)) if d == "output" => source.outputs.push((name, f)),
                    _ => {}
                }
            }
            (4, "}") if !cell.is_empty() => {
                cells.entry(std::mem::take(&mut cell)).or_default();
            }
            _ => {}
        }
    }
    cells
}

/// Evaluate a function with one stack of values and one of operators.
fn evaluate(function: &str, inputs: &HashMap<&str, bool>) -> bool {
    fn strength(operator: char) -> u8 {
        match operator {
            '!' => 4,
            '^' => 3,
            '&' => 2,
            '|' => 1,
            _ => 0,
        }
    }
    fn reduce(values: &mut Vec<bool>, operator: char) {
        let b = values.pop().unwrap();
        let result = match operator {
            '!' => !b,
            '^' => values.pop().unwrap() != b,
            '&' => values.pop().unwrap() & b,
            '|' => values.pop().unwrap() | b,
            other => panic!("unexpected '{other}'"),
        };
        values.push(result);
    }
    let (mut values, mut operators) = (vec![], vec![]);
    let mut text = function;
    while let Some(c) = text.chars().next() {
        let length = text
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(text.len());
        let (token, rest) = text.split_at(length.max(1));
        text = rest;
        match c {
            ' ' => {}
            '(' | '!' => operators.push(c),
            ')' => loop {
                match operators.pop().unwrap() {
                    '(' => break,
                    operator => reduce(&mut values, operator),
                }
            },
            '&' | '|' | '^' => {
                while operators
                    .last()
                    .is_some_and(|o| strength(*o) >= strength(c))
                {
                    reduce(&mut values, operators.pop().unwrap());
                }
                operators.push(c);
            }
            _ => values.push(match token {
                "0" => false,
                "1" => true,
                name => inputs[name],
            }),
        }
    }
    while let Some(operator) = operators.pop() {
        reduce(&mut values, operator);
    }
    assert_eq!(values.len(), 1, "{function}");
    values[0]
}

/// Evaluate what the function of a cell yields.
fn run(ctx: &Context, def: &CellDefOp, arguments: &[bool]) -> Vec<bool> {
    let block = def.function(ctx).unwrap();
    let names: Vec<Value> = block.deref(ctx).arguments().collect();
    assert_eq!(names.len(), arguments.len());
    let mut values: HashMap<Value, bool> =
        names.into_iter().zip(arguments.iter().copied()).collect();
    for op in block.deref(ctx).iter(ctx) {
        if let Some(node) = Operation::get_op::<AndInvOp>(op, ctx) {
            let literals = node.literals(ctx).unwrap();
            let value = literals.iter().all(|(v, inverted)| values[v] != *inverted);
            values.insert(node.result(ctx), value);
        } else if let Some(constant) = Operation::get_op::<ConstantOp>(op, ctx) {
            let value = !constant.get_attr_value(ctx).unwrap().value().is_zero();
            values.insert(constant.result(ctx), value);
        }
    }
    def.yielded(ctx).iter().map(|v| values[v]).collect()
}

/// Compare a cell with its source for every input. Returns how many inputs
/// that were.
fn compare(ctx: &Context, name: &str, def: &CellDefOp, source: &Source) -> usize {
    let flop = def.flop(ctx);
    let inputs = def.inputs(ctx).unwrap();
    let mut names: Vec<&str> = inputs.iter().map(|p| p.name.as_ref()).collect();
    if let Some(next) = &source.next_state {
        // The clock and the asynchronous pins are not arguments.
        let read = |n: &&str| {
            let mut words = next.split(|c: char| !c.is_alphanumeric() && c != '_');
            words.any(|w| w == *n)
        };
        names.retain(read);
        names.push("IQ");
    }
    let rows = 1_usize << names.len();
    let tables = def.truth_tables(ctx).unwrap();
    for row in 0..rows {
        let bits: Vec<bool> = (0..names.len()).map(|i| row >> i & 1 != 0).collect();
        let values: HashMap<&str, bool> = names.iter().copied().zip(bits.clone()).collect();
        let expected: Vec<bool> = match &source.next_state {
            Some(next) => vec![evaluate(next, &values)],
            None => {
                let functions = source.outputs.iter().map(|(_, f)| f.as_ref().unwrap());
                functions.map(|f| evaluate(f, &values)).collect()
            }
        };
        assert_eq!(run(ctx, def, &bits), expected, "{name}, inputs {values:?}");
        let shown: Vec<bool> = tables.iter().map(|t| t.row(row)).collect();
        assert_eq!(shown, expected, "{name}, table, inputs {values:?}");
    }
    if let Some(flop) = flop {
        for ((_, function), shown) in source.outputs.iter().zip(flop.outputs) {
            let expected = match function.as_deref() {
                Some("IQ") => FlopOutput::State,
                Some("IQ_N") => FlopOutput::Inverse,
                other => panic!("{name}: {other:?}"),
            };
            assert_eq!(shown, expected, "{name}");
        }
    }
    rows
}

fn check_corner(corner: &str) {
    let Some(dir) = liberty_files() else { return };
    let path = dir.join(format!("sky130_fd_sc_hd__{corner}.lib"));
    let text = std::fs::read_to_string(path).unwrap();
    let ctx = &mut Context::new();
    pliron_circt::register_all(ctx);
    let liberty = read_liberty(ctx, "sky130_fd_sc_hd".try_into().unwrap(), &text).unwrap();
    verify_op(&liberty.library, ctx).unwrap();

    let sources = scan(&text);
    let cells = liberty.library.cells(ctx);
    assert_eq!((cells.len(), sources.len()), (428, 428));
    let mut classes: BTreeMap<String, usize> = BTreeMap::new();
    let (mut compared, mut rows) = (0, 0);
    for def in &cells {
        let name = def.get_symbol_name(ctx).to_string();
        let source = &sources[&name];
        let names = |pins: Vec<pliron_circt::netlist::Pin>| -> Vec<String> {
            pins.into_iter().map(|p| p.name.into()).collect()
        };
        assert_eq!(names(def.inputs(ctx).unwrap()), source.inputs, "{name}");
        let outputs: Vec<String> = source.outputs.iter().map(|(n, _)| n.clone()).collect();
        assert_eq!(names(def.outputs(ctx).unwrap()), outputs, "{name}");
        assert!(def.get_attr_area(ctx).is_some(), "{name}");
        let class = def.class(ctx).unwrap();
        *classes.entry(format!("{class:?}")).or_default() += 1;
        if class.has_function() {
            rows += compare(ctx, &name, def, source);
            compared += 1;
        }
    }
    eprintln!("{corner}: {compared} functions equal on {rows} inputs; {classes:?}");
    let expected = [
        ("ClockGate", 6),
        ("Flop", 45),
        ("Latch", 18),
        ("Macro", 13),
        ("Tie", 2),
    ];
    for (class, count) in expected {
        assert_eq!(classes[class], count, "{class}");
    }
    // Only the tri-state buffers and inverters are not described.
    for b in &liberty.black_boxes {
        let tri_state = b.cell.contains("__ebuf") || b.cell.contains("__einv");
        assert!(tri_state, "{}: {}", b.cell, b.reason);
        assert_eq!(b.reason, "an output can be high-impedance");
    }
    assert_eq!(
        liberty.black_boxes.len(),
        classes[&format!("{:?}", CellClass::Macro)]
    );
}

/// Every cell with a function of its inputs is found by that function, and the
/// connection says how it computes it.
#[test]
fn every_cell_is_found_by_its_function() {
    let Some(dir) = liberty_files() else { return };
    let path = dir.join("sky130_fd_sc_hd__tt_025C_1v80.lib");
    let text = std::fs::read_to_string(path).unwrap();
    let ctx = &mut Context::new();
    pliron_circt::register_all(ctx);
    let liberty = read_liberty(ctx, "sky130_fd_sc_hd".try_into().unwrap(), &text).unwrap();
    let start = std::time::Instant::now();
    let set = GateSet::new(ctx, &liberty.library);
    let time = start.elapsed();

    let mut cells = 0;
    for def in liberty.library.cells(ctx) {
        let name = def.get_symbol_name(ctx).to_string();
        let class = def.class(ctx).unwrap();
        if !matches!(class, CellClass::Combinational | CellClass::Buffer) {
            assert!(set.skipped.contains(&(name, Skipped::Class(class))));
            continue;
        }
        cells += 1;
        for (output, table) in def.truth_tables(ctx).unwrap().iter().enumerate() {
            let (function, support) = table.without_unused();
            let matches = set.matches(&function);
            let own = matches
                .iter()
                .any(|m| m.gate.cell == name && m.gate.output == output);
            assert!(own, "{name} is not found by its output {output}");
            for m in matches {
                for row in 0..1_usize << support.len() {
                    let pins = m.connection.inputs.iter().enumerate();
                    let pins = pins.fold(0, |pins, (pin, (from, inverted))| {
                        pins | ((row >> from & 1) ^ usize::from(*inverted)) << pin
                    });
                    let result = m.gate.function.row(pins) != m.connection.output_inverted;
                    assert_eq!(result, function.row(row), "{name} as {}", m.gate.cell);
                }
            }
        }
    }
    let gates = set.gates().count();
    let classes = set.class_count();
    eprintln!("{cells} cells, {gates} outputs, {classes} NPN classes, in {time:?}");
    assert_eq!(cells + set.skipped.len(), 428);
}

/// Every table of the three corners is read. The counts come from the text.
#[test]
fn the_timing_of_three_corners_loads() {
    let Some(dir) = liberty_files() else { return };
    for corner in ["tt_025C_1v80", "ss_100C_1v60", "ff_n40C_1v95"] {
        let path = dir.join(format!("sky130_fd_sc_hd__{corner}.lib"));
        let text = std::fs::read_to_string(path).unwrap();
        let timing = read_timing(&text).unwrap();
        let count = |word: &str| text.lines().filter(|l| l.trim().starts_with(word)).count();
        let pins = || timing.cells.values().flat_map(|c| c.pins.values());
        let arcs = || pins().flat_map(|p| &p.arcs);
        let (mut delays, mut checks) = (0, 0);
        for arc in arcs() {
            match &arc.tables {
                ArcTables::Delay { rise, fall } => {
                    delays += usize::from(rise.is_some()) + usize::from(fall.is_some());
                }
                ArcTables::Check { rise, fall } => {
                    checks += usize::from(rise.is_some()) + usize::from(fall.is_some());
                }
            }
        }
        assert_eq!(timing.cells.len(), 428);
        assert_eq!(arcs().count(), count("timing ("), "{corner}");
        assert_eq!(
            delays,
            count("cell_rise (") + count("cell_fall ("),
            "{corner}"
        );
        let constraints = count("rise_constraint (") + count("fall_constraint (");
        assert_eq!(checks, constraints, "{corner}");
        assert!(pins().any(|p| p.capacitance > 0.0));
        eprintln!("{corner}: {delays} delays and {checks} checks");
    }
}

#[test]
fn the_typical_corner_loads() {
    check_corner("tt_025C_1v80");
}

#[test]
fn the_slow_corner_loads() {
    check_corner("ss_100C_1v60");
}

#[test]
fn the_fast_corner_loads() {
    check_corner("ff_n40C_1v95");
}

/// The evaluator of this test agrees with the rules of Liberty.
#[test]
fn the_evaluator_is_right() {
    let inputs = HashMap::from([("a", true), ("b", false), ("c", true)]);
    for (function, value) in [
        ("a & b | c", true),
        ("a & (b | c)", true),
        ("b & (a | c)", false),
        ("!a | !b", true),
        ("!(a | b)", false),
        ("c | a & b ^ c", true),
        ("b & a ^ c", false),
        ("a ^ c", false),
    ] {
        assert_eq!(evaluate(function, &inputs), value, "{function}");
    }
}
