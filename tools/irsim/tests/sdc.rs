//! The timing constraints of R1–R5, read by OpenSTA together with the netlists.
//!
//! OpenSTA only warns about a constraint that it cannot use, and then ignores it:
//! with a wrong name for the clock, no register is checked and nothing fails. So
//! for each design:
//!
//! - it must read the constraints without any message;
//! - its `check_setup` must find no register without a clock, and no path without
//!   a constraint. Both checks must complain about a wrong name for the clock;
//! - its clock must have the period of `config.toml`;
//! - no path from an asynchronous reset is timed. Without the false path, one is.
//!
//! Whether the design is fast enough is only printed. That is decided with the
//! real wires, after place and route.
//!
//! Needs `make tools`, and OpenROAD, which contains OpenSTA: the image of `make
//! flow-pull`, or a command in `OPENROAD` with the PDK in `PDK_ROOT`. With
//! `REQUIRE_OPENROAD=1` the test fails without them. By default it is skipped, with a
//! message.

mod common;

use common::config;
use common::mapping::{CORNER, mapped};
use common::tools::Tools;
use pliron::context::Context;
use pliron_circt::netlist::{ClockPeriod, Timing, write_sdc, write_verilog};
use std::path::Path;
use std::process::Command;

/// The command that runs OpenROAD, or `None` if there is none.
fn openroad() -> Option<String> {
    let given = common::env("OPENROAD", "");
    if !given.is_empty() {
        return Some(given);
    }
    let image = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../flow/image.sh");
    let exists = Command::new(&image).arg("exists").output();
    if exists.is_ok_and(|o| o.status.success()) {
        return Some(format!("'{}' run openroad", image.display()));
    }
    assert!(
        common::env("REQUIRE_OPENROAD", "0") != "1",
        "OpenROAD is not installed: run 'make flow-pull'"
    );
    eprintln!("OpenROAD is not installed: skipping");
    None
}

/// What OpenSTA says about `<top>.v` with these constraints.
struct Report {
    /// While it reads the constraints.
    reading: String,
    /// The complaints of `check_setup`.
    setup: String,
    clocks: String,
    /// The slowest path from the port `rst_n`, if there is such a port.
    reset: String,
    slack: String,
}

fn report(tools: &Tools, openroad: &str, top: &str, sdc: &str) -> Report {
    std::fs::write(tools.dir.join("top.sdc"), sdc).expect("write the constraints");
    let script = format!(
        r#"set hd $::env(PDK_ROOT)/sky130A/libs.ref/sky130_fd_sc_hd
read_lef $hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef $hd/lef/sky130_fd_sc_hd.lef
read_liberty $hd/lib/{CORNER}
read_verilog {top}.v
link_design {top}
puts "== part"
read_sdc top.sdc
puts "== part"
check_setup -verbose
puts "== part"
report_clock_properties
puts "== part"
if {{[llength [get_ports -quiet rst_n]]}} {{ report_checks -from [get_ports rst_n] }}
puts "== part"
report_worst_slack -max
report_worst_slack -min
puts "== part"
"#
    );
    std::fs::write(tools.dir.join("sta.tcl"), script).expect("write the script");
    let command = format!("{openroad} -no_splash -exit sta.tcl");
    let text = tools.run("bash", &["-c"], &command);
    let parts: Vec<&str> = text.split("== part\n").map(str::trim).collect();
    let [_, reading, setup, clocks, reset, slack, _] = parts.as_slice() else {
        panic!("OpenSTA stopped early:\n{text}");
    };
    Report {
        reading: reading.to_string(),
        setup: setup.to_string(),
        clocks: clocks.to_string(),
        reset: reset.to_string(),
        slack: slack.replace('\n', ", "),
    }
}

fn check(design: &str) {
    let Some(openroad) = openroad() else { return };
    let Some(tools) = Tools::find("sdc", design) else {
        return;
    };
    let config = config(design);
    let top = config.top.expect("top in config.toml");
    let period_ps = config.clock_period_ps.expect("clock_period_ns");
    let mut ctx = Context::new();
    pliron_circt::register_all(&mut ctx);
    let (module, library) = mapped(&mut ctx, &tools, design);
    let netlist = write_verilog(&ctx, &[module], &[], &[library]).expect("a netlist");
    std::fs::write(tools.dir.join(format!("{top}.v")), netlist).expect("write the netlist");
    let timing = Timing {
        clocks: vec![ClockPeriod {
            port: config.clock.expect("clock in config.toml"),
            period_ps,
        }],
        io_delay_percent: 20,
    };
    let sdc = write_sdc(&ctx, &module, &[library], &timing).expect("constraints");

    let wrong = sdc.replace("get_ports {clk}", "get_ports {clock}");
    assert_ne!(wrong, sdc, "{design}");
    let r = report(&tools, &openroad, &top, &wrong);
    assert!(
        r.reading.contains("port 'clock' not found"),
        "{}",
        r.reading
    );
    assert!(r.setup.contains("unclocked"), "{design}: {}", r.setup);

    let is_async = design == "R4";
    assert_eq!(sdc.contains("set_false_path"), is_async, "{design}:\n{sdc}");
    if is_async {
        let kept: Vec<&str> = sdc.lines().filter(|l| !l.contains("false_path")).collect();
        let r = report(&tools, &openroad, &top, &kept.join("\n"));
        assert!(r.reset.contains("recovery check"), "{}", r.reset);
    }

    let r = report(&tools, &openroad, &top, &sdc);
    assert_eq!(r.reading, "", "{design}");
    assert_eq!(r.setup, "", "{design}");
    let period = format!("{}.{:02}", period_ps / 1000, period_ps % 1000 / 10);
    let clock = r.clocks.lines().find(|l| l.starts_with("clk "));
    let clock = clock.unwrap_or_else(|| panic!("no clock in:\n{}", r.clocks));
    assert_eq!(clock.split_whitespace().nth(1), Some(&*period), "{clock}");
    if is_async {
        assert_eq!(r.reset, "No paths found.");
    }
    println!("{design}: {period} ns, before place and route: {}", r.slack);
}

#[test]
fn sdc_r1() {
    check("R1");
}

#[test]
fn sdc_r2() {
    check("R2");
}

#[test]
fn sdc_r3() {
    check("R3");
}

#[test]
fn sdc_r4() {
    check("R4");
}

#[test]
fn sdc_r5() {
    check("R5");
}
