//! The delays of `sky130_fd_sc_hd`, compared with OpenSTA.
//!
//! Each combinational cell stands alone, with the same slew at all inputs and a
//! load at each output. The latest arrival at an output is then the largest delay
//! of its arcs, and its slew the largest slew. OpenSTA reads the same Liberty file,
//! at the three corners, also for a slew and a load outside the tables.
//!
//! Needs `make tools`, and `make flow-pull` for OpenROAD, which contains OpenSTA.
//! With `REQUIRE_TOOLS=1` and `REQUIRE_FLOW=1` the test fails without them. By
//! default it is skipped, with a message.

mod common;

use std::fmt::Write;

use common::flow::Flow;
use common::tools::{Tools, liberty_files};
use pliron::{builtin::op_interfaces::SymbolOpInterface, context::Context};
use pliron_circt::netlist::{
    ArcKind, ArcTables, CellClass, Delay, LibraryTiming, PinTiming, read_liberty, read_timing,
};

/// The slew at the inputs in ns, and the load at the outputs in pF.
const POINTS: [(f64, f64); 4] = [(0.05, 0.002), (0.1, 0.02), (0.7, 0.1), (2.0, 0.5)];

/// An instance `u<i>` of each cell, and what there is to measure: the cell and
/// the output of `u<i>`.
fn netlist(text: &str) -> (String, Vec<(usize, String, String)>) {
    let ctx = &mut Context::new();
    pliron_circt::register_all(ctx);
    let liberty = read_liberty(ctx, "lib".try_into().unwrap(), text).unwrap();
    let (mut ports, mut cells, mut outputs) = (String::new(), String::new(), vec![]);
    let mut most_inputs = 0;
    for (u, def) in liberty.library.cells(ctx).into_iter().enumerate() {
        let class = def.class(ctx).unwrap();
        if !matches!(class, CellClass::Combinational | CellClass::Buffer) {
            continue;
        }
        let name = def.get_symbol_name(ctx).to_string();
        let mut pins = vec![];
        for (i, pin) in def.inputs(ctx).unwrap().into_iter().enumerate() {
            pins.push(format!(".{}(i{i})", String::from(pin.name)));
            most_inputs = most_inputs.max(i + 1);
        }
        for pin in def.outputs(ctx).unwrap() {
            let pin = String::from(pin.name);
            pins.push(format!(".{pin}(o{u}{pin})"));
            write!(ports, ", output o{u}{pin}").unwrap();
            outputs.push((u, name.clone(), pin));
        }
        writeln!(cells, "  {name} u{u} ({});", pins.join(", ")).unwrap();
    }
    let inputs: Vec<String> = (0..most_inputs).map(|i| format!("input i{i}")).collect();
    let module = format!(
        "module t ({}{ports});\n{cells}endmodule\n",
        inputs.join(", ")
    );
    (module, outputs)
}

/// The largest of a value over the arcs of a pin, for its rising and falling edge.
fn largest(pin: &PinTiming, value: impl Fn(&Delay) -> f64) -> [f64; 2] {
    let mut most = [f64::NEG_INFINITY; 2];
    for arc in &pin.arcs {
        assert_eq!(arc.kind, ArcKind::Combinational);
        let ArcTables::Delay { rise, fall } = &arc.tables else {
            panic!("a check at an output");
        };
        for (most, table) in most.iter_mut().zip([rise, fall]) {
            *most = most.max(table.as_ref().map_or(*most, &value));
        }
    }
    most
}

/// Compare one line of the report, and return the largest relative difference.
fn compare(timing: &LibraryTiming, cell: &str, pin: &str, point: (f64, f64), line: &str) -> f64 {
    // rise and fall arrival, the pin, and "^ min:max v min:max" for the slew
    let words: Vec<&str> = line.split([' ', ':']).filter(|w| !w.is_empty()).collect();
    let number = |i: usize| -> f64 { words[i].parse().expect(line) };
    let pin = &timing.cells[cell].pins[pin];
    let delay = largest(pin, |d| d.delay.value(point.0, point.1));
    let slew = largest(pin, |d| d.transition.value(point.0, point.1));
    let pairs = [
        (delay[0], number(0)),
        (delay[1], number(1)),
        (slew[0], number(5)),
        (slew[1], number(8)),
    ];
    let differences = pairs.map(|(ours, theirs)| {
        let difference = (ours - theirs).abs();
        // The numbers have six digits after the point.
        let relative = (difference - 2e-6).max(0.0) / theirs.abs();
        assert!(relative < 1e-4, "{cell} at {point:?}: {ours} and '{line}'");
        relative
    });
    differences.into_iter().fold(0.0, f64::max)
}

fn check(corner: &str) {
    let Some(flow) = Flow::find() else { return };
    let Some(tools) = Tools::find("delays", corner) else {
        return;
    };
    let Some(files) = liberty_files() else { return };
    let text = std::fs::read_to_string(files.join(format!("sky130_fd_sc_hd__{corner}.lib")));
    let text = text.expect("read the library");
    let timing = read_timing(&text).unwrap();
    let (module, outputs) = netlist(&text);
    let mut script = String::from(
        "set hd $::env(PDK_ROOT)/sky130A/libs.ref/sky130_fd_sc_hd
read_lef $hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef $hd/lef/sky130_fd_sc_hd.lef
read_liberty cells.lib
read_verilog t.v
link_design t
create_clock -name c -period 10
set_input_delay 0 -clock c [all_inputs]
set_output_delay 0 -clock c [all_outputs]
puts \"== part\"\n",
    );
    for (slew, load) in POINTS {
        let set =
            format!("set_input_transition {slew} [all_inputs]\nset_load {load} [all_outputs]");
        writeln!(script, "{set}").unwrap();
        for (u, _, pin) in &outputs {
            let property = |p: &str| format!("[get_property [get_pins u{u}/{pin}] {p}]");
            let (rise, fall) = (property("arrival_max_rise"), property("arrival_max_fall"));
            // OpenSTA does not write through the buffer of Tcl.
            writeln!(script, "puts -nonewline \"{rise} {fall} \"; flush stdout").unwrap();
            writeln!(script, "report_slews -digits 6 u{u}/{pin}").unwrap();
        }
    }
    for (file, text) in [("cells.lib", &text), ("t.v", &module), ("sta.tcl", &script)] {
        std::fs::write(tools.dir.join(file), text).expect("write a file");
    }
    let text = flow.run(&tools.dir, "openroad -no_splash -exit sta.tcl");
    let (_, report) = text.split_once("== part\n").expect("a report");
    let lines: Vec<&str> = report.lines().collect();
    assert_eq!(lines.len(), POINTS.len() * outputs.len(), "{report}");
    let mut most = 0.0_f64;
    for (lines, point) in lines.chunks(outputs.len()).zip(POINTS) {
        for (line, (_, cell, pin)) in lines.iter().zip(&outputs) {
            most = most.max(compare(&timing, cell, pin, point, line));
        }
    }
    let (count, points) = (outputs.len(), POINTS.len());
    println!(
        "{corner}: {count} outputs at {points} points, within {:.4}%",
        most * 100.0
    );
}

#[test]
fn the_slow_corner_agrees() {
    check("ss_100C_1v60");
}

#[test]
fn the_typical_corner_agrees() {
    check("tt_025C_1v80");
}

#[test]
fn the_fast_corner_agrees() {
    check("ff_n40C_1v95");
}
