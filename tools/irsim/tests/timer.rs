//! The timing of mapped netlists, compared with other programs, and what sizing makes
//! of them.
//!
//! - ABC times the circuits of ISCAS'85, which have no registers.
//! - OpenSTA times R1–R5, at every output of every cell. It also has the last word on
//!   the limits of the library.
//!
//! `g3.rs` proves the netlists after sizing equal to their source.
//!
//! Needs `make tools`, and for OpenSTA `make flow-pull`. With `REQUIRE_TOOLS=1` and
//! `REQUIRE_FLOW=1` the tests fail without them. By default they are skipped, with a
//! message.

mod common;

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

use common::circuits::files;
use common::config;
use common::flow::Flow;
use common::mapping::{
    CORNER, LIBRARY, Mapper, constraints, library, map_all, mapped, sized, timer_options, timing,
};
use common::tools::{Tools, benchmarks, liberty_files};
use pliron::context::Context;
use pliron_circt::netlist::{
    Abc, ArcKind, LibraryTiming, PinTiming, Timer, TimerOptions, size_cells, write_verilog,
};
use pliron_circt::synth::aig_to_module;

/// The most that the arrival at a pin may differ from that of OpenSTA.
const CLOSE: f64 = 0.05;

/// Nothing outside of the module makes a difference.
const ALONE: TimerOptions = TimerOptions {
    period: 0.0,
    clock_slew: 0.0,
    input_delay: 0.0,
    input_slew: 0.0,
    output_delay: 0.0,
    output_load: 0.0,
    wire_load: 0.0,
};

/// The same netlist as ABC reads it: first the names of the ports, and then their
/// directions. For an output that is assigned from a net, the net itself is the output,
/// as ABC puts a buffer at an assignment.
fn for_abc(text: &str) -> String {
    let (head, body) = text.split_once(");\n").expect("a header");
    let (start, ports) = head.split_once('(').expect("ports");
    let (assigned, body): (Vec<&str>, Vec<&str>) = body
        .lines()
        .partition(|l| l.trim_start().starts_with("assign "));
    let assigned: HashMap<&str, &str> = assigned
        .iter()
        .map(|l| l.trim().trim_start_matches("assign ").trim_end_matches(';'))
        .map(|l| l.split_once(" = ").expect("an assignment"))
        .collect();
    let mut declared: BTreeMap<&str, &str> = BTreeMap::new();
    for port in ports.split(',').map(str::trim) {
        let (direction, name) = port.rsplit_once(' ').expect("a port");
        let net = assigned.get(name).copied().unwrap_or(name);
        if direction == "input" {
            declared.insert(net, direction);
        } else {
            declared.entry(net).or_insert(direction);
        }
    }
    let names: Vec<&str> = declared.keys().copied().collect();
    let declared = declared.iter().map(|(name, d)| format!("  {d} {name};\n"));
    let declared: String = declared.collect();
    // A net that is a port now is not declared as a wire too.
    let is_kept = |l: &&&str| {
        let wire = l
            .trim()
            .strip_prefix("wire ")
            .map(|w| w.trim_end_matches(';'));
        wire.is_none_or(|w| !names.contains(&w))
    };
    let body: Vec<&str> = body.iter().filter(is_kept).copied().collect();
    format!(
        "{start}({});\n{declared}{}\n",
        names.join(", "),
        body.join("\n")
    )
}

/// The cells with several arcs between two pins, as an XOR has for its two senses. ABC
/// makes one arc of them, and so finds a longer delay than there is.
fn several_arcs(timing: &LibraryTiming) -> Vec<String> {
    let has_several = |pin: &PinTiming| {
        let delays = pin.arcs.iter().filter(|a| a.kind == ArcKind::Combinational);
        let mut from: Vec<&str> = delays.map(|a| a.from.as_str()).collect();
        let count = from.len();
        from.sort_unstable();
        from.dedup();
        from.len() < count
    };
    let cells = timing.cells.iter();
    let cells = cells.filter(|(_, cell)| cell.pins.values().any(has_several));
    cells.map(|(name, _)| name.clone()).collect()
}

#[test]
fn the_delay_agrees_with_abc() {
    let Some(tools) = Tools::find("timer", "iscas85") else {
        return;
    };
    let Some(benchmarks) = benchmarks() else {
        return;
    };
    let abc = Abc {
        program: tools.abc.clone().into(),
        liberty: liberty_files().expect("the library").join(CORNER),
    };
    let timing = timing(&abc.liberty);
    for circuit in files(&benchmarks.join("iscas85")) {
        let name = &circuit.name;
        let ctx = &mut Context::new();
        pliron_circt::register_all(ctx);
        let library = library(ctx, &abc);
        for cell in several_arcs(&timing) {
            library.mark_dont_use(ctx, &cell).expect("a cell");
        }
        let module = aig_to_module(ctx, &circuit.aig, "top".try_into().expect("a name"));
        let module = module.expect("a module");
        map_all(ctx, &module, &library, &abc, Mapper::OwnDelay);
        let compare = |ctx: &Context| {
            let timer = Timer::new(ctx, &module, &library, &timing, ALONE).expect("the timing");
            let ours = -1000.0 * timer.worst_slack();
            let text = write_verilog(ctx, &[module], &[], &[library]).expect("a netlist");
            std::fs::write(tools.dir.join("top.v"), for_abc(&text)).expect("write the netlist");
            let file = abc.liberty.display();
            let text = tools.run(
                &tools.abc,
                &["-c"],
                &format!("read_lib {file}; read -m top.v; topo; stime"),
            );
            let theirs = text
                .split("Delay =")
                .nth(1)
                .unwrap_or_else(|| panic!("{text}"));
            let theirs: f64 = theirs
                .split_whitespace()
                .next()
                .expect("a delay")
                .trim_end_matches("ps")
                .parse()
                .expect(theirs);
            println!("{name}: {ours:.3} ps, and by ABC {theirs:.3} ps");
            // ABC prints two digits after the point.
            assert!((ours - theirs).abs() < 0.02, "{name}");
        };
        compare(ctx);
        let buffer = format!("{LIBRARY}__buf_4");
        let start = std::time::Instant::now();
        let sizing = size_cells(ctx, &module, &library, &timing, ALONE, &buffer);
        let sizing = sizing.expect("sizes");
        println!("{sizing:?} {:.1?}", start.elapsed());
        assert!(sizing.slack[1] >= sizing.slack[0], "{name}");
        assert_eq!(sizing.violations[1], 0, "{name}");
        compare(ctx);
    }
}

/// Time a netlist with OpenSTA. Returns what it says about each of `pins`, about the
/// worst slack, and about the limits.
fn opensta(tools: &Tools, flow: &Flow, top: &str, pins: &[String]) -> (Vec<String>, f64, String) {
    let mut script = format!(
        "set hd $::env(PDK_ROOT)/sky130A/libs.ref/sky130_fd_sc_hd
read_lef $hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef $hd/lef/sky130_fd_sc_hd.lef
read_liberty $hd/lib/{CORNER}
read_verilog {top}.v
link_design {top}
read_sdc top.sdc
puts \"== part\"
"
    );
    for pin in pins {
        let property = |p: &str| format!("[get_property [get_pins {{{pin}}}] {p}]");
        let (rise, fall) = (property("arrival_max_rise"), property("arrival_max_fall"));
        writeln!(script, "puts \"{rise} {fall}\"").expect("a string");
    }
    script += "puts \"== part\"
report_worst_slack -max
puts \"== part\"
report_check_types -max_slew -max_capacitance -violators
puts \"== part\"
";
    std::fs::write(tools.dir.join("sta.tcl"), script).expect("write the script");
    let text = flow.run(&tools.dir, "openroad -no_splash -exit sta.tcl");
    let parts: Vec<&str> = text.split("== part\n").map(str::trim).collect();
    let [_, arrivals, slack, limits, _] = parts.as_slice() else {
        panic!("OpenSTA stopped early:\n{text}");
    };
    let slack = slack.split_whitespace().last().and_then(|w| w.parse().ok());
    let slack = slack.unwrap_or_else(|| panic!("no slack in:\n{text}"));
    let arrivals = arrivals.lines().map(String::from).collect();
    (arrivals, slack, limits.to_string())
}

fn check(design: &str) {
    let Some(flow) = Flow::find() else { return };
    let Some(tools) = Tools::find("timer", design) else {
        return;
    };
    let top = config(design).top.expect("top in config.toml");
    let mapper = sized(design);
    let Mapper::Sized(period_ps) = mapper else {
        unreachable!("a mapper with sizes");
    };
    let ctx = &mut Context::new();
    pliron_circt::register_all(ctx);
    let (module, library) = mapped(ctx, &tools, design, mapper);
    let netlist = write_verilog(ctx, &[module], &[], &[library]).expect("a netlist");
    std::fs::write(tools.dir.join(format!("{top}.v")), netlist).expect("write the netlist");
    let sdc = constraints(ctx, &module, &library, design);
    std::fs::write(tools.dir.join("top.sdc"), sdc).expect("write the constraints");

    let timing = timing(&liberty_files().expect("the library").join(CORNER));
    let options = timer_options(period_ps);
    let timer = Timer::new(ctx, &module, &library, &timing, options).expect("the timing");
    let ours: Vec<(String, [f64; 2])> = timer
        .arrivals()
        .map(|(cell, output, arrival)| {
            let name = cell.cell(ctx).expect("a cell").cell.to_string();
            let def = library.cell(ctx, &name).expect("a definition");
            let pin = String::from(def.outputs(ctx).expect("pins")[output].name.clone());
            let instance = cell.instance(ctx).expect("a name");
            (format!("{instance}/{pin}"), arrival)
        })
        .collect();
    let pins: Vec<String> = ours.iter().map(|(pin, _)| pin.clone()).collect();
    let (theirs, slack, limits) = opensta(&tools, &flow, &top, &pins);
    assert_eq!(theirs.len(), ours.len(), "{theirs:?}");
    let (mut most, mut compared) = (0.0_f64, 0);
    for ((pin, ours), line) in ours.iter().zip(&theirs) {
        let theirs = line.split_whitespace().map(|w| w.parse::<f64>());
        for (ours, theirs) in ours.iter().zip(theirs) {
            // A pin without a path has no arrival there. That is so behind an
            // asynchronous reset, which is not timed.
            let Some(theirs) = theirs.ok().filter(|t| t.is_finite() && t.abs() < 1e6) else {
                continue;
            };
            let difference = ((ours - theirs).abs() - 1e-3).max(0.0) / theirs.abs().max(1e-3);
            assert!(difference < CLOSE, "{design}: {pin} at {ours}, not {line}");
            (most, compared) = (most.max(difference), compared + 1);
        }
    }
    // At most a tenth of the pins may have no time.
    assert!(compared * 10 >= ours.len() * 2 * 9, "{design}: {compared}");
    println!(
        "{design}: {compared} arrivals within {:.3}%, slack {:.3} and {slack} ns",
        most * 100.0,
        timer.worst_slack()
    );
    assert!((timer.worst_slack() - slack).abs() < 0.02, "{design}");
    assert!(!limits.contains("VIOLATED"), "{design}: {limits}");
    assert!(timer.violations().is_empty(), "{design}");
}

#[test]
fn opensta_agrees_on_r1() {
    check("R1");
}

#[test]
fn opensta_agrees_on_r2() {
    check("R2");
}

#[test]
fn opensta_agrees_on_r3() {
    check("R3");
}

#[test]
fn opensta_agrees_on_r4() {
    check("R4");
}

#[test]
fn opensta_agrees_on_r5() {
    check("R5");
}
