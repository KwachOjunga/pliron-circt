//! The examples in `v-parser/examples/` run through the same pipeline as the
//! binary (file lists, `-y` libraries) and do what their comments say.

use pliron::context::Context;
use std::path::{Path, PathBuf};
use v_parser::driver::{DriverResult, run_pipeline};
use v_parser::link::DesignConfig;
use v_parser::passes::CmdOptions;
use v_parser::sim::Sim;

fn ex(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(rel)
}

fn run(opts: CmdOptions, cfg: &DesignConfig) -> DriverResult {
    let mut ctx = Context::new();
    run_pipeline(&mut ctx, &opts, cfg)
}

fn sync_reset(port: &str) -> DesignConfig {
    DesignConfig {
        reset: Some(port.into()),
        reset_async: Some(false),
        ..Default::default()
    }
}

#[test]
fn counter_imports_and_counts() {
    let opts = CmdOptions {
        files: vec![ex("counter/counter.sv")],
        ..Default::default()
    };
    let res = run(opts, &sync_reset("rst"));
    assert!(res.module.is_some(), "{}", res.render_diagnostics());
    let flat = res.flat.expect("flat");
    let mut sim = Sim::new(&flat);
    sim.set("rst", 1);
    sim.set("en", 1);
    sim.step(); // reset has priority over enable
    assert_eq!(sim.get("count").unwrap().to_u64(), 0);
    sim.set("rst", 0);
    for _ in 0..15 {
        sim.step();
    }
    assert_eq!(sim.get("count").unwrap().to_u64(), 15);
    assert_eq!(sim.get("wrap").unwrap().to_u64(), 1);
    sim.step(); // 4 bits: wraps to 0
    assert_eq!(sim.get("count").unwrap().to_u64(), 0);
}

#[test]
fn project_uses_a_file_list_and_a_library() {
    let opts = CmdOptions {
        file_lists: vec![ex("project/files.f")],
        lib_dirs: vec![ex("project/lib")],
        ..Default::default()
    };
    let res = run(opts, &DesignConfig::default());
    assert!(res.module.is_some(), "{}", res.render_diagnostics());
    let flat = res.flat.expect("flat");
    // `sat_add` came from the library, two levels down.
    assert!(flat.vars.iter().any(|v| v.name == "u_acc.u_add.wide"));
    let mut sim = Sim::new(&flat);
    sim.set("rst_n", 0);
    sim.step();
    sim.set("rst_n", 1);
    sim.set("valid", 1);
    sim.set("sample", 100);
    sim.step();
    sim.step();
    assert_eq!(sim.get("total").unwrap().to_u64(), 200);
    assert_eq!(sim.get("saturated").unwrap().to_u64(), 0);
    sim.step(); // 300 saturates at 255
    assert_eq!(sim.get("total").unwrap().to_u64(), 255);
    assert_eq!(sim.get("saturated").unwrap().to_u64(), 1);
}

#[test]
fn project_without_the_library_reports_the_missing_module() {
    let opts = CmdOptions {
        file_lists: vec![ex("project/files.f")],
        ..Default::default()
    };
    let res = run(opts, &DesignConfig::default());
    assert_eq!(
        res.error_codes(),
        vec!["FE604"],
        "{}",
        res.render_diagnostics()
    );
}

#[test]
fn rejected_example_reports_both_errors() {
    let opts = CmdOptions {
        files: vec![ex("errors/rejected.sv")],
        ..Default::default()
    };
    let res = run(opts, &DesignConfig::default());
    assert_eq!(
        res.error_codes(),
        vec!["FE304", "FE403"],
        "{}",
        res.render_diagnostics()
    );
    assert!(res.module.is_none());
}

#[test]
fn parse_stage_errors_stop_the_pipeline() {
    let opts = CmdOptions {
        files: vec![ex("errors/parse_stage.sv")],
        ..Default::default()
    };
    let res = run(opts, &DesignConfig::default());
    // The latch (FE304) is an elaboration error, so it is not reported yet.
    assert_eq!(
        res.error_codes(),
        vec!["FE204", "FE106"],
        "{}",
        res.render_diagnostics()
    );
}
