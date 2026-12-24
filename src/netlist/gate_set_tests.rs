//! Tests of the gate set on a small library. `tools/irsim/tests/liberty.rs`
//! finds every cell of a real one.

use super::*;
use crate::{
    synth::{TruthTable, npn_tests::connected},
    test_support::context,
};

/// A cell with the inputs `a`, `b` and `c`.
fn cell(name: &str, area: f64, outputs: &[&str], more: &str) -> String {
    let outputs = outputs.iter().enumerate().map(|(i, function)| {
        format!("pin (y{i}) {{ direction : output; function : \"{function}\"; }}")
    });
    let outputs: String = outputs.collect();
    format!(
        "cell ({name}) {{ area : {area}; {more}
         pin (a, b, c) {{ direction : input; }} {outputs} }}\n"
    )
}

fn set(cells: &[String]) -> GateSet {
    let ctx = &mut context();
    let text = format!("library (l) {{ {} }}", cells.concat());
    let liberty = read_liberty(ctx, "l".try_into().unwrap(), &text).unwrap();
    GateSet::new(ctx, &liberty.library)
}

/// The function of two or three inputs with these rows.
fn table(inputs: usize, rows: u64) -> TruthTable {
    TruthTable::from_bits(inputs, rows).unwrap()
}

#[test]
fn a_gate_is_found_through_inverters() {
    let set = set(&[cell("nand", 2.0, &["!(a & c)"], "")]);
    // a & b, a | b, a & !b: all are a NAND with inverters.
    for rows in [0b1000, 0b1110, 0b0010] {
        let function = table(2, rows);
        let matches = set.matches(&function);
        assert_eq!(matches.len(), 1);
        let gate = matches[0].gate;
        assert_eq!((gate.cell.as_str(), &*gate.inputs), ("nand", &[0, 2][..]));
        assert_eq!(
            connected(&gate.function, 2, &matches[0].connection),
            function
        );
    }
    assert_eq!(set.matches(&table(2, 0b0110)), [], "an XOR is not a NAND");
    assert_eq!(set.matches(&table(3, 0x80)), []);
    assert_eq!(set.class_count(), 1);
}

#[test]
fn the_cheapest_gate_comes_first() {
    let set = set(&[
        cell("big", 3.0, &["a & b"], ""),
        cell("small", 1.0, &["a | b"], ""),
        cell("medium", 2.0, &["!(b & c)"], ""),
    ]);
    let matches = set.matches(&table(2, 0b1000));
    let cells: Vec<&str> = matches.iter().map(|m| m.gate.cell.as_str()).collect();
    assert_eq!(cells, ["small", "medium", "big"]);
}

#[test]
fn each_output_of_a_cell_is_a_gate() {
    let set = set(&[cell("half_adder", 1.0, &["a & b", "a ^ b"], "")]);
    for (rows, output) in [(0b1000, 0), (0b0110, 1)] {
        let matches = set.matches(&table(2, rows));
        let gate = matches[0].gate;
        assert_eq!((gate.output, gate.outputs), (output, 2));
    }
}

#[test]
fn a_cell_that_cannot_be_chosen_is_reported() {
    let set = set(&[
        cell("no", 1.0, &["a & b"], "dont_use : true;"),
        cell("one", 1.0, &["a | !a"], ""),
        "cell (fill) { area : 1; }".into(),
        "cell (tie) { area : 1; pin (y) { direction : output; function : \"1\"; } }".into(),
    ]);
    let expected = [
        ("no", Skipped::DontUse),
        ("one", Skipped::Function),
        ("fill", Skipped::Class(CellClass::PhysicalOnly)),
        ("tie", Skipped::Class(CellClass::Tie)),
    ];
    assert_eq!(
        set.skipped,
        expected.map(|(name, why)| (name.to_string(), why))
    );
    assert_eq!(set.gates().count(), 0);
}
