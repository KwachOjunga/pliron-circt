//! `--keep-hierarchy`: one `hw.module` per elaborated module, connected by
//! `hw.instance`, instead of one flattened module.

use pliron::context::Context;
use pliron_circt::hw::InstanceOp;
use std::path::{Path, PathBuf};
use v_parser::driver::{DriverResult, compile_sources, compile_sources_hierarchical, run_pipeline};
use v_parser::link::DesignConfig;
use v_parser::passes::CmdOptions;
use v_parser::print::render_compact_design;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn module_names(ctx: &Context, res: &DriverResult) -> Vec<String> {
    use pliron::builtin::op_interfaces::SymbolOpInterface;
    res.modules
        .iter()
        .map(|m| m.get_symbol_name(ctx).to_string())
        .collect()
}

fn instances(ctx: &Context, res: &DriverResult) -> Vec<(String, String)> {
    use pliron::linked_list::ContainsLinkedList;
    use pliron::operation::Operation;
    let mut out = Vec::new();
    for m in &res.modules {
        let body = m.get_body(ctx);
        for op in body.deref(ctx).iter(ctx) {
            if let Some(i) = Operation::get_op::<InstanceOp>(op, ctx) {
                let name = String::from(i.instance_name(ctx).unwrap());
                let callee: pliron::identifier::Identifier = i.module_name(ctx).unwrap().into();
                out.push((name, callee.to_string()));
            }
        }
    }
    out
}

#[test]
fn r4_keeps_its_three_modules() {
    let dir = root().join("../designs/R4/rtl");
    let opts = CmdOptions {
        files: vec![
            dir.join("uart.sv"),
            dir.join("uart_rx.sv"),
            dir.join("uart_tx.sv"),
        ],
        top: Some("uart".into()),
        keep_hierarchy: true,
        ..Default::default()
    };
    let mut ctx = Context::new();
    let res = run_pipeline(&mut ctx, &opts, &DesignConfig::default());
    assert!(!res.has_errors, "{}", res.render_diagnostics());
    let mut names = module_names(&ctx, &res);
    // The top comes last; children come before it.
    assert_eq!(names.pop().as_deref(), Some("uart"));
    names.sort();
    assert_eq!(names, ["uart_rx", "uart_tx"]);
    assert_eq!(
        instances(&ctx, &res),
        [
            ("u_tx".to_string(), "uart_tx".to_string()),
            ("u_rx".to_string(), "uart_rx".to_string())
        ]
    );
    // Clocks and resets keep their types in every module.
    let text = render_compact_design(&ctx, &res.modules);
    assert!(
        text.contains("module uart_rx(in clk: clock, in rst_n: reset, in rx: i1"),
        "{text}"
    );
    assert!(
        text.contains("u_rx: uart_rx(clk = clk, rst_n = rst_n, rx = rx)"),
        "{text}"
    );
    assert!(text.contains("rx_valid: i1 = u_rx.valid"), "{text}");
}

#[test]
fn the_default_still_flattens() {
    let dir = root().join("../designs/R4/rtl");
    let opts = CmdOptions {
        files: vec![
            dir.join("uart.sv"),
            dir.join("uart_rx.sv"),
            dir.join("uart_tx.sv"),
        ],
        top: Some("uart".into()),
        ..Default::default()
    };
    let mut ctx = Context::new();
    let res = run_pipeline(&mut ctx, &opts, &DesignConfig::default());
    assert_eq!(module_names(&ctx, &res), ["uart"]);
    assert!(instances(&ctx, &res).is_empty());
}

const MULTI: &str = "\
module add #(parameter int W = 4) (input logic [W-1:0] a, input logic [W-1:0] b, output logic [W-1:0] s);
  assign s = a + b;
endmodule
module t(input logic [7:0] a, input logic [3:0] c, output logic [7:0] y, output logic [3:0] z);
  add #(.W(8)) u8(.a(a), .b(8'd3), .s(y));
  add u4(.a(c), .b(c), .s(z));
  add #(.W(8)) v8(.a(a), .b(a), .s());
endmodule
";

#[test]
fn each_parameter_set_is_one_module() {
    let mut ctx = Context::new();
    let res = compile_sources_hierarchical(&mut ctx, &[("t.sv", MULTI)], &DesignConfig::default());
    assert!(!res.has_errors, "{}", res.render_diagnostics());
    let mut names = module_names(&ctx, &res);
    assert_eq!(names.pop().as_deref(), Some("t"));
    names.sort();
    // `W = 8` is one module, shared by `u8` and `v8`; the default is another.
    assert_eq!(names, ["add", "add_W8"]);
    let insts = instances(&ctx, &res);
    assert!(insts.contains(&("u8".into(), "add_W8".into())));
    assert!(insts.contains(&("v8".into(), "add_W8".into())));
    assert!(insts.contains(&("u4".into(), "add".into())));
}

#[test]
fn width_changes_at_output_ports_are_explicit() {
    // `y` is wider than the child's output: zero-extended in the parent.
    let src = "\
module c(input logic [3:0] a, output logic [3:0] o); assign o = a; endmodule
module t(input logic [3:0] a, output logic [7:0] y); c u(.a(a), .o(y)); endmodule
";
    let mut ctx = Context::new();
    let res = compile_sources_hierarchical(&mut ctx, &[("t.sv", src)], &DesignConfig::default());
    assert!(!res.has_errors, "{}", res.render_diagnostics());
    let text = render_compact_design(&ctx, &res.modules);
    assert!(text.contains("y: i8 = {4'd0, u.o}"), "{text}");
    // The flat import of the same design is unaffected.
    let flat = compile_sources(
        &mut Context::new(),
        &[("t.sv", src)],
        &DesignConfig::default(),
    );
    assert!(!flat.has_errors);
}

#[test]
fn every_corpus_design_emits_hierarchically() {
    for (d, top, count) in [
        ("R1", "counter", 1),
        ("R2", "alu", 1),
        ("R3", "fifo", 1),
        ("R4", "uart", 3),
        ("R5", "rv32_exec", 2),
    ] {
        let dir = root().join("../designs").join(d).join("rtl");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        let opts = CmdOptions {
            files,
            top: Some(top.into()),
            keep_hierarchy: true,
            ..Default::default()
        };
        let mut ctx = Context::new();
        let res = run_pipeline(&mut ctx, &opts, &DesignConfig::default());
        assert!(!res.has_errors, "{d}: {}", res.render_diagnostics());
        assert_eq!(res.modules.len(), count, "{d}");
        assert_eq!(
            module_names(&ctx, &res).last().map(String::as_str),
            Some(top)
        );
        assert!(res.module.is_some(), "{d}: the top module is returned");
    }
}
