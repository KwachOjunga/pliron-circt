//! Tests of the Liberty reader on small files. `tools/irsim/tests/liberty.rs`
//! reads a real library.

#![allow(clippy::arithmetic_side_effects)]

use pliron::builtin::op_interfaces::SymbolOpInterface;

use super::*;
use crate::{synth::AndInvOp, test_support::context};
use pliron::{linked_list::ContainsLinkedList, operation::Operation};

fn read(ctx: &mut Context, cells: &str) -> Result<Liberty, LibertyError> {
    let text = format!("library (\"corner\") {{\n{cells}\n}}\n");
    read_liberty(ctx, "lib".try_into().unwrap(), &text)
}

/// Read one cell, which must not be a black box.
fn cell(ctx: &mut Context, text: &str) -> CellDefOp {
    let liberty = read(ctx, text).unwrap();
    assert_eq!(liberty.black_boxes, [], "{text}");
    liberty.library.cells(ctx)[0]
}

/// The reason why the only cell of the file is a black box.
fn reason(text: &str) -> String {
    let ctx = &mut context();
    let liberty = read(ctx, text).unwrap();
    let def = liberty.library.cells(ctx)[0];
    assert_eq!(def.class(ctx).unwrap(), CellClass::Macro);
    assert_eq!(liberty.black_boxes.len(), 1, "{text}");
    liberty.black_boxes[0].reason.clone()
}

fn failure(text: &str) -> LibertyError {
    read(&mut context(), text).err().unwrap()
}

fn assert_contains(text: &str, part: &str) {
    assert!(text.contains(part), "expected '{part}' in: {text}");
}

/// A cell with inputs `a`, `b` and `c`, and output `y`.
fn gate(function: &str) -> String {
    format!(
        "cell (g) {{ area : 1.5;
           pin (a, b, c) {{ direction : input; }}
           pin (y) {{ direction : output; function : \"{function}\"; }} }}"
    )
}

/// A flop with the given lines in its `ff` group.
fn flop_cell(ff: &str) -> String {
    format!(
        "cell (f) {{ ff (IQ, IQN) {{ {ff} }}
           pin (ck) {{ direction : input; clock : true; }}
           pin (d, r, s) {{ direction : input; }}
           pin (q) {{ direction : output; function : \"IQ\"; }}
           pin (qn) {{ direction : output; function : \"IQN\"; }} }}"
    )
}

/// The values that the function of a cell yields, for each input. Bit `i` of
/// the result is the value for inputs that spell `i`, argument 0 lowest.
fn table(ctx: &Context, def: &CellDefOp) -> Vec<u64> {
    let block = def.function(ctx).unwrap();
    let masks = [0xAAAA, 0xCCCC, 0xF0F0, 0xFF00];
    let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
    let all = (1_u64 << (1 << arguments.len())) - 1;
    let mut values: Vec<(Value, u64)> = arguments.into_iter().zip(masks).collect();
    let get = |values: &[(Value, u64)], v: Value| values.iter().find(|x| x.0 == v).unwrap().1;
    for op in block.deref(ctx).iter(ctx) {
        if let Some(node) = Operation::get_op::<AndInvOp>(op, ctx) {
            let literals = node.literals(ctx).unwrap().into_iter();
            let bits = literals.fold(all, |acc, (v, inverted)| {
                let bits = get(&values, v);
                acc & if inverted { !bits } else { bits }
            });
            values.push((node.result(ctx), bits));
        } else if op.deref(ctx).get_num_results() == 1 {
            let v = op.deref(ctx).get_result(0);
            let constant = crate::comb::eval::get_constant_value(ctx, v).unwrap();
            values.push((v, if constant.is_zero() { 0 } else { all }));
        }
    }
    let yielded = def.yielded(ctx).into_iter();
    yielded.map(|v| get(&values, v) & all).collect()
}

/// The table of a function of three inputs.
fn expected(f: impl Fn(bool, bool, bool) -> bool) -> Vec<u64> {
    let bit = |i: u64| u64::from(f(i & 1 != 0, i & 2 != 0, i & 4 != 0)) << i;
    vec![(0..8).map(bit).sum()]
}

// ---------------------------------------------------------------------------
// Functions
// ---------------------------------------------------------------------------

#[test]
fn functions_follow_the_precedence_of_liberty() {
    type F = fn(bool, bool, bool) -> bool;
    let cases: [(&str, F); 20] = [
        ("a & b", |a, b, _| a && b),
        ("a * b", |a, b, _| a && b),
        ("a b", |a, b, _| a && b),
        ("(a)(b)c", |a, b, c| a && b && c),
        ("a | b", |a, b, _| a || b),
        ("a + b + c", |a, b, c| a || b || c),
        ("a ^ b ^ c", |a, b, c| a ^ b ^ c),
        ("!a", |a, _, _| !a),
        ("a'", |a, _, _| !a),
        ("a''", |a, _, _| a),
        ("!!a", |a, _, _| a),
        ("!a'", |a, _, _| a),
        ("(a b)'", |a, b, _| !(a && b)),
        ("!a b", |a, b, _| !a && b),
        ("a' b' + c", |a, b, c| (!a && !b) || c),
        ("a + b c", |a, b, c| a || (b && c)),
        // XOR is stronger than AND.
        ("a & b ^ c", |a, b, c| a && (b ^ c)),
        ("a ^ b & c", |a, b, c| (a ^ b) && c),
        ("a & 1 | b & 0", |a, _, _| a),
        ("(a ^ 1) & !(b ^ 0) | c & c'", |a, b, _| !a && !b),
    ];
    for (function, f) in cases {
        let ctx = &mut context();
        let def = cell(ctx, &gate(function));
        assert_eq!(table(ctx, &def), expected(f), "{function}");
    }
}

#[test]
fn a_function_may_be_constant() {
    let ctx = &mut context();
    let def = cell(ctx, &gate("a a' + 1"));
    assert_eq!(def.class(ctx).unwrap(), CellClass::Combinational);
    assert_eq!(table(ctx, &def), [0xFF]);
}

#[test]
fn malformed_functions_are_errors() {
    let deep = format!("{}a{}", "(".repeat(100), ")".repeat(100));
    for (function, what) in [
        ("", "an operand is missing"),
        ("a &", "an operand is missing"),
        ("a & | b", "unexpected '|'"),
        ("(a", "a ')' is missing"),
        ("a)", "unexpected ')'"),
        ("a ? b", "unexpected '?'"),
        (deep.as_str(), "nested too deeply"),
    ] {
        let e = failure(&gate(function));
        assert_contains(&e.what, what);
        assert_eq!(e.line, 4, "{function}");
    }
    // Long functions are not deep.
    let long = vec!["a"; 5_000].join("&");
    cell(&mut context(), &gate(&long));
}

// ---------------------------------------------------------------------------
// Cells
// ---------------------------------------------------------------------------

#[test]
fn a_gate_has_its_pins_and_attributes() {
    let ctx = &mut context();
    let text = "default_operating_conditions : \"tt\";
        cell (nand) {
          area : 3.75; dont_use : true;
          pg_pin (VDD) { pg_type : primary_power; }
          pg_pin (VPB) { pg_type : nwell; }
          pg_pin (VSS) { pg_type : \"primary_ground\"; }
          pin (A) { direction : input; }
          pin (Y) { direction : output; function : \"!A\"; }
          internal_power () { rise_power (t) { values (\"1, 2\", \\\n \"3, 4\"); } }
        }";
    let liberty = read(ctx, text).unwrap();
    verify_op(&liberty.library, ctx).unwrap();
    assert_eq!(liberty.library.get_symbol_name(ctx).to_string(), "lib");
    let corner = liberty
        .library
        .get_attr_default_corner(ctx)
        .unwrap()
        .clone();
    assert_eq!(String::from(corner), "tt");
    let def = liberty.library.cells(ctx)[0];
    assert_eq!(def.get_symbol_name(ctx).to_string(), "nand");
    assert!(def.is_dont_use(ctx));
    assert_eq!(*def.get_attr_area(ctx).unwrap(), FPDoubleAttr::from(3.75));
    let supply = |name, kind| Pin::new(name, PinDirection::Inout, kind);
    let pins = [
        Pin::input("A"),
        Pin::output("Y"),
        supply("VDD", PinKind::Power),
        supply("VPB", PinKind::Power),
        supply("VSS", PinKind::Ground),
    ];
    assert_eq!(def.pins(ctx).unwrap(), pins);
}

#[test]
fn cells_without_state_have_the_right_class() {
    let input = "pin (A) { direction : input; }";
    let output = |f: &str| format!("pin (Y) {{ direction : output; function : \"{f}\"; }}");
    let cases = [
        (format!("{input}{}", output("(A)")), CellClass::Buffer),
        (format!("{input}{}", output("!A")), CellClass::Combinational),
        (output("1"), CellClass::Tie),
        (output("!1"), CellClass::Tie),
        (input.to_string(), CellClass::PhysicalOnly),
        (String::new(), CellClass::PhysicalOnly),
    ];
    for (pins, class) in cases {
        let ctx = &mut context();
        let def = cell(ctx, &format!("cell (c) {{ {pins} }}"));
        assert_eq!(def.class(ctx).unwrap(), class, "{pins}");
        assert!(!def.is_dont_use(ctx));
        assert!(def.get_attr_area(ctx).is_none());
    }
}

#[test]
fn a_flop_has_its_state() {
    let ctx = &mut context();
    let ff = "clocked_on : \"!ck\"; next_state : \"d ^ IQN\"; clear : \"r'\"; preset : \"s\";";
    let def = cell(ctx, &flop_cell(ff));
    let asynchronous = |pin: &str, active| {
        Some(AsyncPin {
            pin: pin.to_string().into(),
            active,
        })
    };
    let flop = FlopAttr {
        edge: ClockEdge::Falling,
        clear: asynchronous("r", ActiveLevel::Low),
        preset: asynchronous("s", ActiveLevel::High),
        outputs: vec![FlopOutput::State, FlopOutput::Inverse],
    };
    assert_eq!(def.flop(ctx), Some(flop));
    let kinds: Vec<PinKind> = def.pins(ctx).unwrap().iter().map(|p| p.kind).collect();
    use PinKind::*;
    assert_eq!(kinds, [Clock, Data, AsyncReset, AsyncSet, Data, Data]);
    // The arguments are d and the state: d ^ !state.
    assert_eq!(table(ctx, &def), [0b1001]);
}

#[test]
fn an_inverted_output_function_is_the_other_state() {
    let ctx = &mut context();
    let text = flop_cell("clocked_on : ck; next_state : d;")
        .replace("\"IQ\"", "\"!IQN\"")
        .replace("\"IQN\"", "\"IQ'\"");
    let def = cell(ctx, &text);
    let outputs = def.flop(ctx).unwrap().outputs;
    assert_eq!(outputs, [FlopOutput::State, FlopOutput::Inverse]);
}

#[test]
fn scan_pins_are_found_in_the_pin_or_in_the_test_cell() {
    let pins = |si: &str, se: &str| {
        format!(
            "cell (f) {{ ff (IQ, IQN) {{ clocked_on : ck; next_state : \"d se' + si se\"; }}
               pin (ck, d) {{ direction : input; }}
               pin (si) {{ direction : input; {si} }}
               pin (se) {{ direction : input; {se} }}
               pin (q) {{ direction : output; function : IQ; }}"
        )
    };
    let on_pin = pins("nextstate_type : scan_in;", "nextstate_type : scan_enable;") + "}";
    let in_test = pins("", "")
        + "test_cell () { pin (si) { direction : input; signal_type : test_scan_in; }
             pin (se) { direction : input; signal_type : test_scan_enable; } } }";
    for text in [on_pin, in_test] {
        let ctx = &mut context();
        let def = cell(ctx, &text);
        let kinds: Vec<PinKind> = def.inputs(ctx).unwrap().iter().map(|p| p.kind).collect();
        use PinKind::*;
        assert_eq!(kinds, [Clock, Data, ScanIn, ScanEnable]);
    }
}

#[test]
fn latches_and_clock_gates_have_a_class_only() {
    let ctx = &mut context();
    let latch = "cell (l) { latch (IQ, IQN) { enable : \"!g\"; data_in : d; clear : \"!r\"; }
        pin (d, g, r) { direction : input; }
        pin (q) { direction : output; function : IQ; } }";
    let def = cell(ctx, latch);
    assert_eq!(def.class(ctx).unwrap(), CellClass::Latch);
    let kinds: Vec<PinKind> = def.inputs(ctx).unwrap().iter().map(|p| p.kind).collect();
    assert_eq!(kinds, [PinKind::Data, PinKind::Clock, PinKind::AsyncReset]);

    let gate = "cell (g) { clock_gating_integrated_cell : \"latch_posedge_precontrol\";
        statetable (\"ck en\", m) { table : \"x\"; }
        pin (ck) { direction : input; clock : true; clock_gate_clock_pin : true; }
        pin (en) { direction : input; clock_gate_enable_pin : true; }
        pin (te) { direction : input; clock_gate_test_pin : true; }
        pin (m) { direction : internal; }
        pin (gck) { direction : output; clock_gate_out_pin : true; } }";
    let def = cell(ctx, gate);
    assert_eq!(def.class(ctx).unwrap(), CellClass::ClockGate);
    let kinds: Vec<PinKind> = def.pins(ctx).unwrap().iter().map(|p| p.kind).collect();
    use PinKind::*;
    assert_eq!(kinds, [Clock, Data, ScanEnable, Clock]);
    assert_contains(
        &reason(&gate.replace("latch_posedge_precontrol", "latch_negedge")),
        "type 'latch_negedge'",
    );
    assert_contains(
        &reason(&gate.replace("clock_gate_out_pin : true;", "")),
        "an output that is not the clock",
    );
    assert_contains(
        &reason(&gate.replace("clock_gate_clock_pin : true;", "")),
        "one clock and one output",
    );
}

#[test]
fn unsupported_behaviour_makes_a_black_box() {
    let pins = "pin (a, b) { direction : input; }";
    let cases = [
        (
            format!("{pins} pin (y) {{ direction : output; function : a; three_state : b; }}"),
            "high-impedance",
        ),
        (
            "pin (p) { direction : inout; }".into(),
            "a bidirectional pin",
        ),
        (
            format!("{pins} pin (y) {{ direction : output; }}"),
            "an output has no function",
        ),
        (
            format!("{pins} pin (y) {{ direction : output; function : VDD; }}"),
            "a function uses 'VDD'",
        ),
        (
            "pin (a) { direction : input; clock : true; }
             pin (y) { direction : output; function : a; }"
                .into(),
            "a clock, but no state",
        ),
        (
            "statetable (a, b) { }".into(),
            "a statetable is not supported",
        ),
        ("ff_bank (a, b, 2) { }".into(), "a ff_bank is not supported"),
        (
            "latch (a, b) { } ff (a, b) { }".into(),
            "more than one state",
        ),
        (
            format!("{pins} latch (I, IN) {{ data_in : a; }}"),
            "the latch has no enable",
        ),
        (
            format!("{pins} latch (I, IN) {{ data_in : a; enable : b; }}"),
            "the latch has no output",
        ),
        (
            format!("{pins} ff (I, IN) {{ next_state : a; clocked_on : b; }}"),
            "the flop has no output",
        ),
    ];
    for (body, why) in cases {
        assert_contains(&reason(&format!("cell (c) {{ {body} }}")), why);
    }
}

#[test]
fn an_unusual_flop_is_a_black_box() {
    for (ff, why) in [
        ("next_state : d;", "the flop has no clock"),
        ("clocked_on : ck;", "the flop has no next state"),
        (
            "clocked_on : ck; clocked_on_also : r; next_state : d;",
            "the flop has two clocks",
        ),
        (
            "clocked_on : \"ck d\"; next_state : d;",
            "its clocked_on is not",
        ),
        (
            "clocked_on : ck; next_state : d; clear : \"r + s\";",
            "its clear is not",
        ),
        (
            "clocked_on : ck; next_state : d; preset : q;",
            "its preset is not",
        ),
        (
            "clocked_on : ck; next_state : ck;",
            "its next state uses 'ck'",
        ),
        (
            "clocked_on : ck; next_state : \"d r\"; clear : r;",
            "its next state uses 'r'",
        ),
    ] {
        assert_contains(&reason(&flop_cell(ff)), why);
    }
    let text = flop_cell("clocked_on : ck; next_state : d;").replace("\"IQ\"", "\"IQ & d\"");
    assert_contains(&reason(&text), "an output of the flop is not its state");
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[test]
fn what_would_make_the_pins_wrong_is_an_error() {
    for (text, what) in [
        ("cell () { }", "a cell must have one name"),
        ("cell (a) { } cell (a) { }", "two cells named 'a'"),
        ("cell (\"a b\") { }", "cannot be the name of a cell"),
        ("cell (a) { area : big; }", "the area 'big' is not a number"),
        ("cell (a) { bus (d) { } }", "a bus of pins is not supported"),
        (
            "cell (a) { bundle (d) { } }",
            "a bundle of pins is not supported",
        ),
        ("cell (a) { pin (p) { } }", "a pin has no direction"),
        (
            "cell (a) { pin () { direction : input; } }",
            "a pin has no name",
        ),
        (
            "cell (a) { pin (p) { direction : up; } }",
            "the direction 'up'",
        ),
        ("cell (a) { pg_pin (p) { } }", "the pg_type ''"),
        (
            "cell (a) { ff (IQ) { } }",
            "must name its state and the inverse",
        ),
        (
            "cell (a) { pin (p, p) { direction : input; } }",
            "two pins named 'p'",
        ),
    ] {
        let e = failure(text);
        assert_contains(&e.what, what);
        assert_eq!(e.line, 2, "{text}");
        assert_contains(&e.to_string(), "line 2: ");
    }
}

#[test]
fn malformed_files_are_errors() {
    let deep = "a () {".repeat(100);
    for (text, line, what) in [
        ("", 1, "the file ends inside a group"),
        ("library (a) {\n", 2, "the file ends inside a group"),
        ("library (a) { }\n x", 2, "found 'x' after the library"),
        ("cell (a) { }", 1, "does not contain a library"),
        ("a : b;", 1, "must start with a group"),
        ("a (b);", 1, "must start with a group"),
        ("library (a) {\n b c }", 2, "expected ':' or '('"),
        ("library (a) { b : ; }", 1, "has no value"),
        ("library (a) { b : \"c\n; }", 1, "a string has no end"),
        ("library (a) {\n /* }", 2, "a comment has no end"),
        ("library (a { }", 1, "expected ')'"),
        ("library (a) { ? }", 1, "expected a name, found '?'"),
        (deep.as_str(), 1, "nested too deeply"),
    ] {
        let e = read_liberty(&mut context(), "lib".try_into().unwrap(), text);
        let e = e.err().unwrap();
        assert_contains(&e.what, what);
        assert_eq!(e.line, line, "{text}");
    }
}

#[test]
fn the_syntax_is_tolerant() {
    let ctx = &mut context();
    let text = "/* a */ library(a){ // b
        time_unit : \"1ns\"
        define (x, y, string)
        cell(c){;pin(A){direction:input}pin(Y){direction:output;function:\"A\";};}
        };";
    let liberty = read_liberty(ctx, "lib".try_into().unwrap(), text).unwrap();
    assert_eq!(liberty.library.cells(ctx).len(), 1);
}

/// A file that was cut off anywhere is an error, and never a panic.
#[test]
fn every_prefix_of_a_file_is_an_error() {
    let ff = "clocked_on : ck; next_state : \"d é\"; clear : \"!r\";";
    let text = format!("library (l) {{ {} {} }}", gate("a ^ b"), flop_cell(ff));
    let ctx = &mut context();
    for (end, _) in text.char_indices() {
        let name = "lib".try_into().unwrap();
        assert!(read_liberty(ctx, name, &text[..end]).is_err());
    }
}
