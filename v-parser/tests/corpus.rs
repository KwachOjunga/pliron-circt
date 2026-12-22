//! The reference corpus R1–R5 (`designs/`), imported and checked.
//!
//! Every design must import and verify. When Verilator is installed, the
//! import is also checked cycle by cycle against the Verilator trace of the
//! original RTL: the same stimulus goes into [`Sim`] and every output must
//! match on every cycle. Gate G1 (`tools/irsim/tests/g1.rs`) makes the same
//! comparison on the emitted IR.

use pliron::context::Context;
use std::path::{Path, PathBuf};
use std::process::Command;
use v_parser::driver::{compile_sources, elaborate_sources, parse_design_config};
use v_parser::graph::{Dir, Driver, SigKind};
use v_parser::link::DesignConfig;
use v_parser::sim::Sim;

fn designs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../designs")
}

fn sources(design: &str) -> Vec<(String, String)> {
    let dir = designs().join(design).join("rtl");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("rtl directory")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "sv" || e == "v"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).expect("read rtl");
            (p.display().to_string(), text)
        })
        .collect()
}

fn config(design: &str) -> DesignConfig {
    let text = std::fs::read_to_string(designs().join(design).join("config.toml")).expect("config");
    parse_design_config(&text).expect("valid config")
}

/// The config without its synchronous-reset declaration. R3 and R5 keep some
/// registers unreset inside their reset process; holding them during a
/// declared reset needs decision D1, so they import with the reset as
/// ordinary logic, which has the same behaviour.
fn config_without_sync_reset(design: &str) -> DesignConfig {
    let mut c = config(design);
    if c.reset_async == Some(false) {
        c.reset = None;
        c.reset_async = None;
        c.reset_active_low = None;
    }
    c
}

fn refs(srcs: &[(String, String)]) -> Vec<(&str, &str)> {
    srcs.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect()
}

fn import(design: &str, cfg: &DesignConfig) {
    let srcs = sources(design);
    let mut ctx = Context::new();
    let res = compile_sources(&mut ctx, &refs(&srcs), cfg);
    assert!(
        !res.has_errors && res.module.is_some(),
        "{design} does not import:\n{}",
        res.render_diagnostics()
    );
}

#[test]
fn r1_imports_with_its_declared_sync_reset() {
    let cfg = config("R1");
    import("R1", &cfg);
    // The declared reset makes `count` a synchronous `seq.firreg`.
    let res = elaborate_sources(&refs(&sources("R1")), &cfg);
    let flat = res.flat.expect("flat");
    let count = flat.vars.iter().find(|v| v.name == "count").expect("count");
    match &count.driver {
        Driver::Reg(r) => {
            let rr = r.reset.as_ref().expect("reset");
            assert!(!rr.is_async && !rr.active_low);
        }
        other => panic!("count is not a register: {other:?}"),
    }
    let rst = flat.port("rst").expect("rst");
    assert_eq!(flat.var(rst.var).kind, SigKind::Reset);
}

#[test]
fn r2_imports() {
    import("R2", &config("R2"));
}

#[test]
fn r3_imports() {
    import("R3", &config_without_sync_reset("R3"));
}

#[test]
fn r4_imports_with_async_reset_and_hierarchy() {
    let cfg = config("R4");
    import("R4", &cfg);
    let res = elaborate_sources(&refs(&sources("R4")), &cfg);
    let flat = res.flat.expect("flat");
    assert_eq!(flat.var(flat.port("clk").unwrap().var).kind, SigKind::Clock);
    assert_eq!(
        flat.var(flat.port("rst_n").unwrap().var).kind,
        SigKind::Reset
    );
    // Hierarchy is flattened, with instance paths in the names.
    let state = flat
        .vars
        .iter()
        .find(|v| v.name == "u_rx.state")
        .expect("u_rx.state");
    match &state.driver {
        Driver::Reg(r) => {
            let rr = r.reset.as_ref().expect("async reset");
            assert!(rr.is_async && rr.active_low);
        }
        other => panic!("u_rx.state is not a register: {other:?}"),
    }
}

#[test]
fn r5_imports() {
    import("R5", &config_without_sync_reset("R5"));
}

/// R3 and R5 with their sync reset declared stop at FE412 (decision D1).
#[test]
fn declared_sync_reset_with_unreset_registers_needs_d1() {
    for d in ["R3", "R5"] {
        let res = elaborate_sources(&refs(&sources(d)), &config(d));
        assert!(
            res.error_codes().iter().all(|c| c == "FE412"),
            "{d}: {:?}",
            res.error_codes()
        );
        assert!(!res.error_codes().is_empty(), "{d}");
    }
}

// -------------------------------------------------------------------------
// Cycle-by-cycle comparison with Verilator
// -------------------------------------------------------------------------

fn verilator_trace(design: &str) -> Option<String> {
    let trace = designs().join("build").join(design).join("trace.txt");
    if !trace.exists() {
        let ok = Command::new("verilator")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            eprintln!("verilator is not installed: skipping the {design} trace comparison");
            return None;
        }
        let status = Command::new("make")
            .arg("-C")
            .arg(designs())
            .arg(format!("sim-{design}"))
            .output()
            .expect("run make");
        assert!(
            status.status.success(),
            "make sim-{design} failed:\n{}",
            String::from_utf8_lossy(&status.stderr)
        );
    }
    Some(std::fs::read_to_string(trace).expect("trace"))
}

fn parse_line(line: &str) -> (u64, Vec<(String, u64)>) {
    let mut it = line.split_whitespace();
    let cycle = it.next().expect("cycle").parse().expect("cycle number");
    let vals = it
        .map(|kv| {
            let (k, v) = kv.split_once('=').expect("key=value");
            (
                k.to_string(),
                u64::from_str_radix(v, 16).expect("hex value"),
            )
        })
        .collect();
    (cycle, vals)
}

/// Replay a trace: before each edge, apply the sampled inputs; after it,
/// compare every output. `loopback` connects an output to an input (R4's
/// testbench wires `tx` to `rx`).
fn compare(design: &str, cfg: &DesignConfig, loopback: Option<(&str, &str)>) {
    let Some(trace) = verilator_trace(design) else {
        return;
    };
    let srcs = sources(design);
    let res = elaborate_sources(&refs(&srcs), cfg);
    let diag = res.render_diagnostics();
    let flat = res.flat.unwrap_or_else(|| panic!("{design}: {diag}"));
    let mut sim = Sim::new(&flat);
    let outputs: Vec<String> = flat
        .ports
        .iter()
        .filter(|p| p.dir == Dir::Out)
        .map(|p| p.name.clone())
        .collect();
    let mut checked = 0;
    for line in trace.lines() {
        let (cycle, vals) = parse_line(line);
        for (k, v) in &vals {
            if !outputs.contains(k) {
                sim.set(k, *v);
            }
        }
        if let Some((from, to)) = loopback {
            let v = sim.get(from).expect("loopback source");
            sim.set(to, v.to_u64());
        }
        sim.step();
        for (k, want) in &vals {
            if outputs.contains(k) {
                let got = sim.get(k).expect("output").to_u64();
                assert_eq!(
                    got, *want,
                    "{design} cycle {cycle}: {k} = {got:#x}, Verilator has {want:#x}\n{line}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "{design}: nothing compared");
}

#[test]
fn r1_matches_verilator() {
    compare("R1", &config("R1"), None);
}

#[test]
fn r2_matches_verilator() {
    compare("R2", &config("R2"), None);
}

#[test]
fn r3_matches_verilator() {
    compare("R3", &config_without_sync_reset("R3"), None);
}

#[test]
fn r4_matches_verilator() {
    compare("R4", &config("R4"), Some(("tx", "rx")));
}

#[test]
fn r5_matches_verilator() {
    compare("R5", &config_without_sync_reset("R5"), None);
}
