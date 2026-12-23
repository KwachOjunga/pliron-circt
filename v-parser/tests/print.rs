//! The compact printer (`--format compact`).

use pliron::context::Context;
use std::path::{Path, PathBuf};
use v_parser::driver::{compile_sources, parse_design_config, run_pipeline};
use v_parser::link::DesignConfig;
use v_parser::passes::CmdOptions;
use v_parser::print::render_compact;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn compact(opts: CmdOptions, cfg: &DesignConfig) -> String {
    let mut ctx = Context::new();
    let res = run_pipeline(&mut ctx, &opts, cfg);
    let module = res
        .module
        .unwrap_or_else(|| panic!("{}", res.render_diagnostics()));
    render_compact(&ctx, &module)
}

/// No op fell back to pliron's generic syntax, and every operand resolved.
fn assert_fully_compact(text: &str) {
    for line in text.lines() {
        assert!(!line.contains("<?>"), "unresolved operand: {line}");
        assert!(!line.contains("[] []"), "generic fallback: {line}");
        assert!(!line.contains("builtin."), "generic type: {line}");
    }
}

#[test]
fn counter_prints_exactly() {
    let opts = CmdOptions {
        files: vec![root().join("examples/counter/counter.sv")],
        ..Default::default()
    };
    let cfg = DesignConfig {
        reset: Some("rst".into()),
        reset_async: Some(false),
        ..Default::default()
    };
    let expected = "\
module counter(in clk: clock, in rst: reset, in en: i1, out count: i4, out wrap: i1)
  count: i4 = reg(clk, next = %1, reset = rst sync active_high -> 4'd0)
  wrap: i1 = and en, %2
  %0: i4 = add count, 4'd1
  %1: i4 = mux en ? %0 : count
  %2: i1 = icmp eq count, 4'd15
  out count, wrap
";
    assert_eq!(compact(opts, &cfg), expected);
}

#[test]
fn constants_chosen_for_x_are_marked() {
    let mut ctx = Context::new();
    let src = "module t(output logic [3:0] y); assign y = 4'b10x1; endmodule";
    let res = compile_sources(&mut ctx, &[("t.sv", src)], &DesignConfig::default());
    let text = render_compact(&ctx, &res.module.expect("module"));
    assert!(text.contains("y: i4 = 4'd9/*x*/"), "{text}");
}

#[test]
fn corpus_and_examples_print_without_fallback() {
    for d in ["R1", "R2", "R3", "R4", "R5"] {
        let dir = root().join("../designs").join(d);
        let mut cfg =
            parse_design_config(&std::fs::read_to_string(dir.join("config.toml")).unwrap())
                .unwrap();
        // R3 and R5 need decision D1 with their sync reset declared.
        if cfg.reset_async == Some(false) && d != "R1" {
            cfg.reset = None;
            cfg.reset_async = None;
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("rtl"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        let text = compact(
            CmdOptions {
                files,
                ..Default::default()
            },
            &cfg,
        );
        assert_fully_compact(&text);
        if d == "R3" {
            assert!(text.contains("memory read-first last-wins"), "{text}");
            assert!(text.contains("<= wdata if"), "{text}");
        }
        if d == "R4" {
            assert!(text.contains("u_rx.state: i2 = reg(clk"), "{text}");
            assert!(text.contains("async active_low"), "{text}");
        }
    }
    let text = compact(
        CmdOptions {
            file_lists: vec![root().join("examples/project/files.f")],
            lib_dirs: vec![root().join("examples/project/lib")],
            ..Default::default()
        },
        &DesignConfig::default(),
    );
    assert_fully_compact(&text);
    assert!(text.contains("u_acc.u_add.wide: i9 = add"), "{text}");
}
