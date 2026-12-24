//! From the mapped netlist to a layout, with OpenROAD-flow-scripts (ORFS).
//!
//! ORFS gets our netlist and our constraints, skips its own synthesis, and runs from
//! floorplan to the final GDSII. Then:
//!
//! - what ORFS started from must be our netlist, byte for byte;
//! - no step may report an error, and the final report must have its timing;
//! - the router must report no violation, of the design rules or of an antenna;
//! - the power grid must reach the cells, and lose less than 5% of the voltage;
//! - at the slow, the typical and the fast corner, each path must meet setup and hold,
//!   and no pin may have a slope or a load above its limit;
//! - the netlist at the end, with the buffers and the clock tree that ORFS added, must
//!   be equal to the source, by the proof of gate G3. A wrong cell in it must be found;
//! - for R1–R4, that netlist with the delays of its cells and wires must repeat what
//!   the source does in simulation (`gate_sim.rs`).
//!
//! Then comes signoff (gate G4): the DRC and LVS of the GDSII, antennas, and density.
//!
//! The result stays in `target/tmp/layout-<design>/work`. Each run starts from
//! nothing, because ORFS takes the log of a step that failed as done.
//!
//! Needs `make tools` and `make flow-pull`. With `REQUIRE_TOOLS=1` and `REQUIRE_FLOW=1`
//! the test fails without them. By default it is skipped, with a message.

mod common;

use common::config;
use common::flow::Flow;
use common::gate_sim::{GateSim, source_trace};
use common::mapping::{Mapper, constraints, mapped};
use common::package::Package;
use common::proof::{Proof, Verdict};
use common::signoff::{MOST, Signoff, instances};
use common::tools::Tools;
use pliron::context::Context;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// The number with this name in a file of metrics, which has one on each line.
fn metric(file: &Path, name: &str) -> f64 {
    let text = std::fs::read_to_string(file).expect("the metrics");
    let prefix = format!("\"{name}\":");
    let line = text.lines().find_map(|l| l.trim().strip_prefix(&prefix));
    let line = line.unwrap_or_else(|| panic!("{} has no {name}:\n{text}", file.display()));
    let value = line.trim().trim_end_matches(',');
    value.parse().expect("a number")
}

/// The corners of the library: slow, typical and fast.
const CORNERS: [&str; 3] = ["ss_100C_1v60", "tt_025C_1v80", "ff_n40C_1v95"];

/// The worst slack for setup and for hold, in ns, of the layout at `corner`.
///
/// This is not the report of ORFS: OpenSTA starts anew from the cells and the wires of the
/// layout, the library of the PDK, and the constraints that we wrote. The cells come from
/// the database, because `6_final.v` leaves out the antenna diodes, which are a load.
fn slack(flow: &Flow, tools: &Tools, top: &str, corner: &str) -> [f64; 2] {
    let base = format!("work/results/sky130hd/{top}/base/6_final");
    let script = format!(
        r#"set hd $::env(PDK_ROOT)/sky130A/libs.ref/sky130_fd_sc_hd
read_liberty $hd/lib/sky130_fd_sc_hd__{corner}.lib
read_db {base}.odb
puts "== part"
read_sdc {top}.sdc
set_propagated_clock [all_clocks]
read_spef {base}.spef
check_setup -verbose
report_check_types -violators -max_slew -max_capacitance
puts "== part"
puts "[worst_slack -max] [worst_slack -min]"
set_clock_uncertainty 100 [all_clocks]
puts "[worst_slack -max] [worst_slack -min]"
puts "== part"
"#
    );
    let file = format!("sta-{corner}.tcl");
    std::fs::write(tools.dir.join(&file), script).expect("write the script");
    let text = flow.run(&tools.dir, &format!("openroad -no_splash -exit {file}"));
    let parts: Vec<&str> = text.split("== part\n").map(str::trim).collect();
    let [_, messages, slacks, _] = parts.as_slice() else {
        panic!("OpenSTA stopped early:\n{text}");
    };
    assert_eq!(*messages, "", "{top} at {corner}");
    let slacks: Vec<f64> = slacks
        .split_whitespace()
        .map(|s| s.parse().expect("a slack"))
        .collect();
    let [setup, hold, late, early] = slacks[..] else {
        panic!("not four numbers: {slacks:?}");
    };
    // No path can meet a clock that is wrong by 100 ns.
    assert!(late < 0.0 && early < 0.0, "{top} at {corner}: {slacks:?}");
    [setup, hold]
}

/// Gate G4 for the layout in `results`. `last` is its netlist, which is proved equal to
/// the source.
fn signoff(flow: &Flow, dir: &Path, results: &Path, top: &str, last: &str) {
    let dir = dir.join("signoff");
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove the last run");
    }
    std::fs::create_dir(&dir).expect("make the directory");
    for file in ["6_final.gds", "6_final.odb"] {
        std::fs::copy(results.join(file), dir.join(file)).expect("copy the layout");
    }
    let layout = Signoff {
        flow,
        dir: &dir,
        top,
    };
    let gds = "6_final.gds";

    assert_eq!(layout.klayout_drc(gds), 0, "{top}: KLayout DRC");
    assert_eq!(layout.magic_drc(gds, ""), 0, "{top}: Magic DRC");
    assert_eq!(layout.extract(gds, "6_final.odb"), "", "{top}: antennas");
    assert_eq!(layout.via_antennas("6_final.odb", ""), 0, "{top}: vias");
    assert_eq!(layout.too_dense(gds, &MOST), [""; 0], "{top}: density");

    let netlist = std::fs::read_to_string(dir.join("lvs.v")).expect("lvs.v");
    assert!(
        instances(&netlist) == instances(last),
        "{top}: other netlist"
    );
    assert!(layout.lvs("lvs.v"), "{top}: LVS");
    let wrong = netlist.replacen("nand2_1", "nor2_1", 1);
    assert!(instances(&wrong) != instances(last), "{top}: same netlist");
    std::fs::write(dir.join("wrong.v"), wrong).expect("write the netlist");
    assert!(!layout.lvs("wrong.v"), "{top}: LVS of a wrong cell");
}

/// Each check of G4 must find a fault. R1 is enough for that, and fast. It has a directory
/// of its own, so that the reports in `signoff` stay those of the layout.
fn faults(flow: &Flow, dir: &Path) {
    let (from, dir) = (dir.join("signoff"), dir.join("faults"));
    std::fs::create_dir_all(&dir).expect("make the directory");
    for file in ["6_final.gds", "6_final.odb"] {
        std::fs::copy(from.join(file), dir.join(file)).expect("copy the layout");
    }
    let layout = Signoff {
        flow,
        dir: &dir,
        top: "counter",
    };
    // Metal 1 has to be 0.14 um wide.
    let thin = "box 0um 0um 5um 0.10um\npaint metal1\ngds write thin.gds";
    assert!(layout.magic_drc("6_final.gds", thin) > 0);
    assert!(layout.klayout_drc("thin.gds") > 0);
    let missing = AssertUnwindSafe(|| layout.magic_drc("missing.gds", ""));
    assert!(catch_unwind(missing).is_err(), "no layout has no errors");
    let plate = layout.antenna_of_a_plate();
    assert!(plate.contains("Antenna violation detected at plane metal1"));
    // A limit that no via can keep.
    let strict = "[[[ord::get_db_tech] findLayer via] getDefaultAntennaRule] setPAR 0.001";
    assert!(layout.via_antennas("6_final.odb", strict) > 0);
    let dense = layout.too_dense("6_final.gds", &[("m1_all", 1.0)]);
    assert_eq!(dense.len(), 1, "{dense:?}");
}

/// How many cycles of the source the layout must repeat. The testbench of R4 runs for
/// longer, until it has sent all its bytes.
const CYCLES: usize = 2000;

/// The layout must do what the source does, with the delays of the slow and of the fast
/// corner. `setup` is the worst slack at the slow corner.
fn gate_simulation(flow: &Flow, tools: &Tools, design: &str, top: &str, setup: f64) {
    let config = config(design);
    let period = config.clock_period_ps.expect("a period in config.toml") as f64 / 1000.0;
    let sim = GateSim {
        flow,
        tools,
        design,
        top,
        clock: config.clock.as_deref().expect("clock in config.toml"),
        trace: source_trace(tools, design, CYCLES),
    };
    let [slow, _, fast] = CORNERS;
    std::thread::scope(|s| {
        for corner in [slow, fast] {
            let sim = &sim;
            s.spawn(move || {
                sim.delays(corner);
                let run = sim.replay(corner, period);
                assert_eq!(
                    (run.wrong, run.never_known, run.violations),
                    (0, 0, 0),
                    "{design} at {corner}:\n{}",
                    run.first
                );
                println!(
                    "{design} at {corner}: {} cycles as in the source",
                    sim.trace.lines().count()
                );
            });
        }
    });
    // Twice as fast as the slowest path allows, so the delays must be in use.
    let run = sim.replay(slow, (period - setup) / 2.0);
    assert!(run.wrong > 0 && run.violations > 0, "{design}: {run:?}");
}

fn check(design: &str) {
    let Some(flow) = Flow::find() else { return };
    let Some(tools) = Tools::find("layout", design) else {
        return;
    };
    let package = Package::begin(&tools, design);
    let top = config(design).top.expect("top in config.toml");
    let work = tools.dir.join("work");
    if work.exists() {
        std::fs::remove_dir_all(&work).expect("remove the last run");
    }
    let mut ctx = Context::new();
    pliron_circt::register_all(&mut ctx);
    let (module, library) = mapped(&mut ctx, &tools, design, Mapper::Abc);
    let sdc = constraints(&ctx, &module, &library, design);
    let proof = Proof::new(&tools, design, Mapper::Abc);
    let settings = common::designs().join("../flow/designs/sky130hd");
    let write = |file: &str, text: &str| {
        std::fs::write(tools.dir.join(file), text).expect("write the file");
    };
    write(&format!("{top}.v"), &proof.text);
    write(&format!("{top}.sdc"), &sdc);
    for file in [&format!("{design}/config.mk"), "common.mk", "antennas.tcl"] {
        let text = std::fs::read_to_string(settings.join(file)).expect("the settings");
        write(file.rsplit('/').next().expect("a name"), &text);
    }

    let command =
        r#"make -C "$FLOW_HOME" DESIGN_CONFIG="$PWD/config.mk" WORK_HOME="$PWD/work" 2>&1"#;
    write("orfs.log", &flow.run(&tools.dir, command));

    let part = |kind: &str| work.join(kind).join("sky130hd").join(&top).join("base");
    let (results, logs) = (part("results"), part("logs"));
    let read = |file: &str| std::fs::read_to_string(results.join(file)).expect("a result");
    assert!(
        read("1_2_yosys.v") == proof.text,
        "{design}: not our netlist"
    );

    let mut steps = 0;
    for entry in std::fs::read_dir(&logs).expect("the logs") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|e| e == "json") {
            let name = path.file_stem().expect("a name").to_string_lossy();
            let text = std::fs::read_to_string(&path).expect("the metrics");
            let errors = text.lines().find(|l| l.contains("flow__errors__count\""));
            let errors = errors.unwrap_or_else(|| panic!("{design}: {name} did not end"));
            assert!(
                errors.trim_end_matches(',').ends_with(": 0"),
                "{name}: {errors}"
            );
            steps += 1;
        }
    }
    assert!(steps >= 10, "{design}: only {steps} steps");
    let routed = logs.join("5_2_route.json");
    for name in ["route__drc_errors", "antenna__violating__nets"] {
        assert_eq!(metric(&routed, &format!("detailedroute__{name}")), 0.0);
    }
    let gds = std::fs::read(results.join("6_final.gds")).expect("the layout");
    // The first record of a GDSII file, HEADER, is 6 bytes long.
    assert!(gds.starts_with(&[0, 6, 0, 2]), "{design}: not a GDSII file");

    let last = read("6_final.v");
    let wrong = last.replacen("nand2_1", "nor2_1", 1);
    assert_ne!(wrong, last, "{design}");
    assert_eq!(proof.prove(&wrong), Verdict::Differs, "{design}");
    assert_eq!(proof.prove(&last), Verdict::Equal, "{design}");

    signoff(&flow, &tools.dir, &results, &top, &last);
    if design == "R1" {
        faults(&flow, &tools.dir);
    }

    let end = logs.join("6_report.json");
    let of = |name: &str| metric(&end, &format!("finish__{name}"));
    for net in ["VDD", "VSS"] {
        // In volts, of 1.8 V. There is no such number for a net without a grid.
        let drop = of(&format!(
            "design_powergrid__drop__worst__net:{net}__corner:typical"
        ));
        assert!(
            (0.0..0.09).contains(&drop),
            "{design}: {net} drops by {drop} V"
        );
    }
    let mut timing = String::new();
    for corner in CORNERS {
        let [setup, hold] = slack(&flow, &tools, &top, corner);
        let line = format!("{corner}: slack {setup:.2} ns for setup, {hold:.2} ns for hold");
        println!("{design} at {line}");
        timing += &format!("{line}\n");
        assert!(setup >= 0.0 && hold >= 0.0, "{design} at {corner}");
    }
    if design != "R5" {
        let [setup, _] = slack(&flow, &tools, &top, CORNERS[0]);
        gate_simulation(&flow, &tools, design, &top, setup);
    }
    println!(
        "{design}: {} cells on {} um2, {:.0}% full, {} bytes of GDSII",
        of("design__instance__count__stdcell"),
        of("design__die__area"),
        100.0 * of("design__instance__utilization"),
        gds.len()
    );
    if let Some(package) = package {
        let last = results.join("6_final");
        package.gds(&last.with_extension("gds"), &format!("{top}.gds"));
        package.write(&format!("{top}.v"), &proof.text);
        package.write(&format!("{top}.sdc"), &sdc);
        let file = |kind: &str| format!("{top}.layout.{kind}");
        package.copy(&last.with_extension("v"), &file("v"));
        package.copy(&last.with_extension("def"), &file("def"));
        package.undated(&last.with_extension("spef"), &file("spef"), "*DATE ");
        package.proof("layout");
        assert_eq!(proof.prove(&proof.text), Verdict::Equal, "{design}");
        package.proof("netlist");

        package.write("reports/timing.txt", timing);
        package.copy(&logs.join("6_report.json"), "reports/metrics.json");
        let signoff = tools.dir.join("signoff");
        for report in [
            "drc.lyrdb",
            "drc.log",
            "extract.log",
            "density.log",
            "lvs.out",
        ] {
            package.copy(&signoff.join(report), &format!("reports/{report}"));
        }
        if design != "R5" {
            for corner in [CORNERS[0], CORNERS[2]] {
                let sdf = tools.dir.join(format!("gate-{corner}.sdf"));
                package.undated(&sdf, &file(&format!("{corner}.sdf")), "(DATE ");
                let period = config(design).clock_period_ps.expect("a period") as f64 / 1000.0;
                let log = tools.dir.join(format!("replay-{corner}-{period:.3}.log"));
                package.copy(&log, &format!("reports/simulation-{corner}.log"));
            }
        }
        package.end();
    }
}

#[test]
fn layout_r1() {
    check("R1");
}

#[test]
fn layout_r2() {
    check("R2");
}

#[test]
fn layout_r3() {
    check("R3");
}

#[test]
fn layout_r4() {
    check("R4");
}

#[test]
#[ignore = "slow: ten times the cells of the others"]
fn layout_r5() {
    check("R5");
}
