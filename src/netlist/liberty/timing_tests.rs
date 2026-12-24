//! Tests of the timing reader on small files. `tools/irsim/tests/liberty.rs`
//! reads a real library, and `tools/irsim/tests/delays.rs` compares with OpenSTA.

use super::*;

const TEMPLATES: &str = "
    lu_table_template (by_both) { variable_1 : input_net_transition;
        variable_2 : total_output_net_capacitance; index_1 (\"1, 3\"); index_2 (\"10, 20\"); }
    lu_table_template (turned) { variable_1 : total_output_net_capacitance;
        variable_2 : input_net_transition; index_1 (\"10, 20\"); index_2 (\"1, 3\"); }
    lu_table_template (by_load) { variable_1 : total_output_net_capacitance;
        index_1 (\"10, 20\"); }
    lu_table_template (by_slew) { variable_1 : related_pin_transition; index_1 (\"1, 3\"); }
    lu_table_template (check) { variable_1 : constrained_pin_transition;
        variable_2 : related_pin_transition; index_1 (\"1, 3\"); index_2 (\"5, 6\"); }
    lu_table_template (strange) { variable_1 : temperature; index_1 (\"1\"); }";

fn read(units: &str, pin: &str) -> Result<PinTiming, LibertyError> {
    let text = format!("library (l) {{ {units} {TEMPLATES}\ncell (g) {{ pin (y) {{ {pin} }} }} }}");
    let timing = read_timing(&text)?;
    Ok(timing.cells["g"].pins["y"].clone())
}

/// The table `cell_rise` with this text.
fn table(text: &str) -> Result<Table, String> {
    let pin = format!(
        "timing () {{ related_pin : a; cell_rise {text}
         rise_transition (scalar) {{ values (\"0\"); }} }}"
    );
    let pin = read("", &pin).map_err(|e| e.what)?;
    match &pin.arcs[0].tables {
        ArcTables::Delay {
            rise: Some(rise), ..
        } => Ok(rise.delay.clone()),
        other => panic!("{other:?}"),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_table_is_interpolated_in_both_directions() {
    let t = table("(by_both) { values (\"1, 2\", \"5, 10\"); }").unwrap();
    assert_eq!(t.axes(), (&[1.0, 3.0][..], &[10.0, 20.0][..]));
    // The corners, the middle of an edge, the middle, and outside.
    for (slew, load, value) in [
        (1.0, 10.0, 1.0),
        (1.0, 20.0, 2.0),
        (3.0, 10.0, 5.0),
        (3.0, 20.0, 10.0),
        (2.0, 10.0, 3.0),
        (1.0, 15.0, 1.5),
        (2.0, 15.0, 4.5),
        (5.0, 10.0, 9.0),
        (1.0, 0.0, 0.0),
        (1.0, 40.0, 4.0),
    ] {
        assert!(close(t.value(slew, load), value), "{slew} {load}");
    }
}

#[test]
fn the_order_of_the_variables_does_not_matter() {
    let t = table("(by_both) { values (\"1, 2\", \"5, 10\"); }").unwrap();
    assert_eq!(table("(turned) { values (\"1, 5\", \"2, 10\"); }"), Ok(t));
}

#[test]
fn a_table_may_have_one_variable_or_none() {
    let t = table("(by_load) { values (\"1, 2\"); }").unwrap();
    assert!(close(t.value(7.0, 15.0), 1.5));
    let t = table("(by_slew) { values (\"1, 2\"); }").unwrap();
    assert!(close(t.value(2.0, 7.0), 1.5));
    let t = table("(scalar) { values (\"4\"); }").unwrap();
    assert!(close(t.value(2.0, 7.0), 4.0));
}

#[test]
fn a_table_can_have_its_own_points() {
    let t = table("(by_load) { index_1 (\"0, 1\"); values (\"1, 2\"); }").unwrap();
    assert!(close(t.value(0.0, 0.5), 1.5));
}

#[test]
fn units_are_converted() {
    let units = "time_unit : \"1ps\"; capacitive_load_unit (1, ff);";
    let pin = "direction : input; capacitance : 2; max_transition : 1500;
        timing () { related_pin : a; cell_fall (by_both) { values (\"1, 2\", \"5, 10\"); }
          fall_transition (by_both) { values (\"1, 2\", \"5, 10\"); } }";
    let pin = read(units, pin).unwrap();
    assert!(close(pin.capacitance, 0.002) && close(pin.rise_capacitance, 0.002));
    assert!(close(pin.max_transition.unwrap(), 1.5));
    let ArcTables::Delay {
        rise: None,
        fall: Some(fall),
    } = &pin.arcs[0].tables
    else {
        panic!("{pin:?}");
    };
    assert!(close(fall.delay.value(0.003, 0.02), 0.01));
}

#[test]
fn the_library_has_defaults() {
    let units = "default_input_pin_cap : 0.5; default_max_transition : 1.5;";
    let pin = read(units, "direction : input;").unwrap();
    assert_eq!((pin.capacitance, pin.max_transition), (0.5, Some(1.5)));
    assert_eq!(
        read("", "direction : input;").unwrap(),
        PinTiming::default()
    );
}

#[test]
fn an_arc_says_where_it_starts_and_what_it_means() {
    let pin = "timing () { related_pin : \"a b\"; timing_sense : negative_unate; when : \"!c\"; }
        timing () { related_pin : ck; timing_type : setup_rising;
          rise_constraint (check) { values (\"1, 2\", \"3, 4\"); } }
        timing () { related_pin : ck; timing_type : skew_rising; }";
    let arcs = read("", pin).unwrap().arcs;
    let from: Vec<&str> = arcs.iter().map(|a| a.from.as_str()).collect();
    assert_eq!(from, ["a", "b", "ck", "ck"]);
    assert_eq!(arcs[1].sense, Some(Sense::Negative));
    assert_eq!(arcs[1].when.as_deref(), Some("!c"));
    assert_eq!(arcs[1].kind, ArcKind::Combinational);
    assert_eq!(arcs[2].kind, ArcKind::Setup(Edge::Rising));
    assert_eq!(arcs[3].kind, ArcKind::Other("skew_rising".into()));
    let ArcTables::Check {
        rise: Some(rise), ..
    } = &arcs[2].tables
    else {
        panic!("{arcs:?}");
    };
    // By the slew of the clock first.
    assert!(close(rise.value(6.0, 1.0), 2.0));
}

#[test]
fn what_cannot_be_understood_is_an_error() {
    for (text, what) in [
        (
            "(strange) { values (\"1\"); }",
            "a table by 'temperature' is not supported",
        ),
        (
            "(missing) { values (\"1\"); }",
            "there is no table template 'missing'",
        ),
        (
            "(by_load) { values (\"1\"); }",
            "the table has 1 values, not 2",
        ),
        ("(by_load) { values (\"1, x\"); }", "'x' is not a number"),
        (
            "(by_load) { index_1 (\"2, 1\"); values (\"1, 2\"); }",
            "the index_1 does not increase",
        ),
        ("(by_load) { }", "the table has no values"),
    ] {
        assert_eq!(table(text).unwrap_err(), what);
    }
    let unit = read("time_unit : \"1s\";", "").unwrap_err();
    assert_eq!(unit.what, "the time_unit '1s' is not known");
    let unit = read("capacitive_load_unit (1, nf);", "").unwrap_err();
    assert_eq!(unit.what, "the capacitive_load_unit is not known");
    let arc = read("", "timing () { }").unwrap_err();
    assert_eq!(
        (arc.line, arc.what.as_str()),
        (12, "the timing has no related_pin")
    );
}
