//! From the mapped netlist to a layout, with OpenROAD-flow-scripts (ORFS).
//!
//! ORFS gets our netlist and our constraints, skips its own synthesis, and runs from
//! floorplan to the final GDSII. Then:
//!
//! - what ORFS started from must be our netlist, byte for byte;
//! - no step may report an error, and the final report must have its timing;
//! - the router must report no violation, of the design rules or of an antenna;
//! - the power grid must reach the cells, and lose less than 5% of the voltage;
//! - the netlist at the end, with the buffers and the clock tree that ORFS added, must
//!   be equal to the source, by the proof of gate G3. A wrong cell in it must be found.
//!
//! This is not signoff (gate G4): the DRC and LVS of the GDSII come later.
//!
//! The result stays in `target/tmp/layout-<design>/work`. Each run starts from
//! nothing, because ORFS takes the log of a step that failed as done.
//!
//! Needs `make tools` and `make flow-pull`. With `REQUIRE_TOOLS=1` and `REQUIRE_FLOW=1`
//! the test fails without them. By default it is skipped, with a message.

mod common;

use common::config;
use common::flow::Flow;
use common::mapping::{constraints, mapped};
use common::proof::{Proof, Verdict};
use common::tools::Tools;
use pliron::context::Context;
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

fn check(design: &str) {
    let Some(flow) = Flow::find() else { return };
    let Some(tools) = Tools::find("layout", design) else {
        return;
    };
    let top = config(design).top.expect("top in config.toml");
    let work = tools.dir.join("work");
    if work.exists() {
        std::fs::remove_dir_all(&work).expect("remove the last run");
    }
    let mut ctx = Context::new();
    pliron_circt::register_all(&mut ctx);
    let (module, library) = mapped(&mut ctx, &tools, design);
    let sdc = constraints(&ctx, &module, &library, design);
    let proof = Proof::new(&tools, design);
    let settings = common::designs().join("../flow/designs/sky130hd");
    let write = |file: &str, text: &str| {
        std::fs::write(tools.dir.join(file), text).expect("write the file");
    };
    write(&format!("{top}.v"), &proof.text);
    write(&format!("{top}.sdc"), &sdc);
    for file in [&format!("{design}/config.mk"), "common.mk"] {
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

    let end = logs.join("6_report.json");
    let of = |name: &str| metric(&end, &format!("finish__{name}"));
    for net in ["VDD", "VSS"] {
        // In volts, of 1.8 V. There is no such number for a net without a grid.
        let drop = of(&format!(
            "design_powergrid__drop__worst__net:{net}__corner:default"
        ));
        assert!(
            (0.0..0.09).contains(&drop),
            "{design}: {net} drops by {drop} V"
        );
    }
    println!(
        "{design}: {} cells on {} um2, {:.0}% full, slack {:.2} ns for setup and {:.2} ns for hold, \
         {} bytes of GDSII",
        of("design__instance__count__stdcell"),
        of("design__die__area"),
        100.0 * of("design__instance__utilization"),
        of("timing__setup__ws"),
        of("timing__hold__ws"),
        gds.len()
    );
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
