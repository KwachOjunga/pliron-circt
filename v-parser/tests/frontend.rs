//! The language contract of `docs/frontend_subset.md`: one test per rejected
//! construct (matched by code, as the contract asks), and semantic tests for
//! the rules that decide what accepted code means.

use pliron::context::Context;
use v_parser::driver::{DriverResult, compile_sources, elaborate_sources};
use v_parser::graph::{Driver, Op};
use v_parser::link::DesignConfig;
use v_parser::sim::Sim;

fn elab(src: &str) -> DriverResult {
    elaborate_sources(&[("t.sv", src)], &DesignConfig::default())
}

fn elab_cfg(src: &str, cfg: &DesignConfig) -> DriverResult {
    elaborate_sources(&[("t.sv", src)], cfg)
}

/// `src` must fail with error `code` (and may report others).
fn rejects(code: &str, src: &str) {
    let r = elab(src);
    assert!(
        r.error_codes().iter().any(|c| c == code),
        "expected {code}, got {:?}:\n{}",
        r.error_codes(),
        r.render_diagnostics()
    );
    // Every error has a location.
    for d in r.diagnostics.iter().filter(|d| d.is_error()) {
        assert!(
            d.span.is_known() || d.code.0 == 603,
            "{code}: no location for {d:?}"
        );
    }
}

fn accepts(src: &str) -> DriverResult {
    let r = elab(src);
    assert!(
        !r.has_errors,
        "unexpected errors:\n{}",
        r.render_diagnostics()
    );
    // And the emitted IR verifies.
    let mut ctx = Context::new();
    let c = compile_sources(&mut ctx, &[("t.sv", src)], &DesignConfig::default());
    assert!(
        !c.has_errors && c.module.is_some(),
        "emission failed:\n{}",
        c.render_diagnostics()
    );
    r
}

fn m(body: &str) -> String {
    format!(
        "module t(input logic clk, input logic [7:0] a, input logic [7:0] b, input logic en, output logic [7:0] y);\n{body}\nendmodule\n"
    )
}

// -------------------------------------------------------------------------
// FE1xx: constructs outside the subset
// -------------------------------------------------------------------------

#[test]
fn fe100_interface() {
    rejects(
        "FE100",
        "interface bus_if; logic a; endinterface\nmodule t(input logic a, output logic y); assign y = a; endmodule",
    );
}

#[test]
fn fe101_non_ansi_header() {
    rejects(
        "FE101",
        "module m(a, y); input a; output y; assign y = a; endmodule",
    );
}

#[test]
fn fe102_inout() {
    rejects(
        "FE102",
        "module m(inout wire pad, output logic y); assign y = 1'b0; endmodule",
    );
}

#[test]
fn fe103_wildcard_connection() {
    rejects(
        "FE103",
        "module c(input logic a, output logic y); assign y = a; endmodule\nmodule t(input logic a, output logic y); c u(.*); endmodule",
    );
}

#[test]
fn fe104_latch_and_level_lists() {
    rejects("FE104", &m("always @(a) y = a & b;"));
    rejects("FE104", &m("always_latch if (en) y = a;"));
}

#[test]
fn fe105_mixed_event_control() {
    rejects("FE105", &m("always @(posedge clk or en) y <= a;"));
}

#[test]
fn fe106_delays() {
    rejects("FE106", &m("assign #2 y = a;"));
    rejects("FE106", &m("always_ff @(posedge clk) y <= #1 a;"));
}

#[test]
fn fe107_undeclared() {
    rejects("FE107", &m("assign y = undeclared;"));
}

#[test]
fn fe108_resolved_nets() {
    rejects("FE108", &m("wor w; assign y = a;"));
}

#[test]
fn fe109_functions() {
    rejects(
        "FE109",
        &m(
            "function automatic logic [7:0] f(input logic [7:0] x); return x; endfunction\nassign y = a;",
        ),
    );
}

#[test]
fn fe110_power_needs_constants() {
    rejects("FE110", &m("assign y = a ** b;"));
    accepts(&m("localparam int P = 2 ** 3; assign y = a + P;"));
}

#[test]
fn fe111_packed_struct_and_2d_packed() {
    rejects("FE111", &m("logic [3:0][7:0] w; assign y = a;"));
}

#[test]
fn fe112_2d_unpacked() {
    rejects("FE112", &m("logic [7:0] mm [4][4]; assign y = a;"));
}

#[test]
fn fe113_procedural_loop() {
    rejects(
        "FE113",
        &m("always_comb begin y = a; for (int i = 0; i < 4; i++) y = y + b; end"),
    );
}

#[test]
fn fe114_packages() {
    rejects(
        "FE114",
        "package p; localparam int W = 8; endpackage\nmodule t(input logic a, output logic y); assign y = a; endmodule",
    );
}

#[test]
fn fe115_non_synthesizable_types() {
    rejects("FE115", &m("real r; assign y = a;"));
}

#[test]
fn fe116_inside_and_operator_assignment() {
    rejects("FE116", &m("always_comb y = (a inside {1, 2}) ? a : b;"));
    rejects("FE116", &m("always_comb begin y = a; y += b; end"));
}

#[test]
fn fe117_assertions() {
    rejects(
        "FE117",
        &m("assert property (@(posedge clk) en); assign y = a;"),
    );
}

#[test]
fn fe118_system_tasks() {
    rejects("FE118", &m("always_comb begin y = a; $display(\"x\"); end"));
}

#[test]
fn fe119_gate_primitives() {
    rejects(
        "FE119",
        "module t(input logic a, input logic b, output logic y); and g1(y, a, b); endmodule",
    );
}

#[test]
fn fe120_initial() {
    rejects("FE120", &m("initial y = 0; assign y = a;"));
}

#[test]
fn fe121_force() {
    rejects("FE121", &m("always_comb begin y = a; force y = 0; end"));
}

// -------------------------------------------------------------------------
// FE2xx: 4-state policy
// -------------------------------------------------------------------------

#[test]
fn fe201_assigned_x_is_zero_with_x_assumed() {
    let r = accepts("module t(output logic [3:0] y); assign y = 4'b10x1; endmodule");
    let flat = r.flat.unwrap();
    let Driver::Comb(n) = flat.vars.iter().find(|v| v.name == "y").unwrap().driver else {
        panic!("y is not combinational");
    };
    match &flat.graph.node(n).op {
        Op::Const { value, x_assumed } => {
            assert_eq!(value.to_u64(), 0b1001);
            assert!(*x_assumed);
        }
        other => panic!("not a constant: {other:?}"),
    }
}

#[test]
fn fe202_x_in_an_operand() {
    rejects(
        "FE202",
        &m("always_comb if (a == 8'bxxxx0000) y = a; else y = b;"),
    );
}

#[test]
fn fe203_x_in_case_item() {
    rejects(
        "FE203",
        &m("always_comb case (a[1:0]) 2'b1x: y = a; default: y = b; endcase"),
    );
}

#[test]
fn fe204_case_equality() {
    rejects("FE204", &m("always_comb if (a === b) y = a; else y = b;"));
}

#[test]
fn fe205_tri_state() {
    rejects("FE205", &m("assign y = en ? a : 'z;"));
}

// -------------------------------------------------------------------------
// FE3xx: drivers and processes
// -------------------------------------------------------------------------

#[test]
fn fe301_two_drivers() {
    rejects("FE301", &m("assign y = a; always_comb y = b;"));
}

#[test]
fn fe302_undriven() {
    rejects("FE302", &m("logic [7:0] t; assign y = t;"));
    rejects(
        "FE302",
        "module t(input logic a, output logic y, output logic z); assign y = a; endmodule",
    );
}

#[test]
fn fe303_combinational_loop() {
    let r = elab(&m(
        "logic [7:0] p, q; assign p = q; assign q = p; assign y = p;",
    ));
    assert!(
        r.error_codes().iter().any(|c| c == "FE303"),
        "{}",
        r.render_diagnostics()
    );
    assert!(r.render_diagnostics().contains("combinational loop"));
}

#[test]
fn fe304_inferred_latch() {
    let r = elab(&m("always_comb if (en) y = a;"));
    assert!(r.error_codes().iter().any(|c| c == "FE304"));
    assert!(
        r.render_diagnostics().contains("'y'"),
        "the error names the variable"
    );
    // A default assignment makes it complete.
    accepts(&m("always_comb begin y = b; if (en) y = a; end"));
    // So does a default arm.
    accepts(&m(
        "always_comb case (a[0]) 1'b0: y = a; default: y = b; endcase",
    ));
    // So do labels that cover every value, without a default.
    let src = "module t(input logic [1:0] s, output logic [7:0] y);\ntypedef enum logic [1:0] {A, B, C, D} st_t;\nalways_comb unique case (s) A: y = 8'd1; B: y = 8'd2; C: y = 8'd3; D: y = 8'd4; endcase\nendmodule";
    assert_eq!(eval(src, &[("s", 3)]), 4);
    // But not labels that miss a value.
    rejects(
        "FE304",
        &m("always_comb case (a[1:0]) 2'd0: y = a; 2'd1: y = b; 2'd2: y = a; endcase"),
    );
}

#[test]
fn fe305_read_before_assigned() {
    rejects("FE305", &m("always_comb begin y = y + 1; end"));
}

#[test]
fn fe306_nonblocking_in_comb() {
    rejects("FE306", &m("always_comb y <= a;"));
}

#[test]
fn fe307_blocking_temp_read_elsewhere() {
    rejects(
        "FE307",
        &m("logic [7:0] t; always_ff @(posedge clk) begin t = a; y <= t; end assign q = t;")
            .replace(
                "output logic [7:0] y);",
                "output logic [7:0] y, output logic [7:0] q);",
            ),
    );
    // A temporary used only in its own process is fine.
    accepts(&m(
        "always_ff @(posedge clk) begin logic [7:0] t; t = a + b; y <= t; end",
    ));
}

// -------------------------------------------------------------------------
// FE4xx: clocks and resets
// -------------------------------------------------------------------------

#[test]
fn fe401_derived_clock() {
    rejects(
        "FE401",
        &m("logic g; assign g = clk & en; always_ff @(posedge g) y <= a;"),
    );
}

#[test]
fn fe402_clock_as_data() {
    rejects(
        "FE402",
        &m("always_ff @(posedge clk) y <= a; logic z; assign z = clk;"),
    );
}

#[test]
fn fe403_falling_edge_clock() {
    rejects("FE403", &m("always_ff @(negedge clk) y <= a;"));
}

#[test]
fn fe404_two_clocks() {
    rejects(
        "FE404",
        "module t(input logic ca, input logic cb, input logic d, output logic p, output logic q);\nalways_ff @(posedge ca) p <= d;\nalways_ff @(posedge cb) q <= d;\nendmodule",
    );
}

#[test]
fn fe405_config_clock_mismatch() {
    let cfg = DesignConfig {
        clock: Some("clock".into()),
        ..Default::default()
    };
    let r = elab_cfg(&m("always_ff @(posedge clk) y <= a;"), &cfg);
    assert!(
        r.error_codes().iter().any(|c| c == "FE405"),
        "{:?}",
        r.error_codes()
    );
}

const RST: &str =
    "module t(input logic clk, input logic rst_n, input logic [7:0] a, output logic [7:0] y);\n";

#[test]
fn fe406_reset_polarity_mismatch() {
    rejects(
        "FE406",
        &format!(
            "{RST}always_ff @(posedge clk or negedge rst_n) if (rst_n) y <= '0; else y <= a;\nendmodule"
        ),
    );
}

#[test]
fn fe407_reset_value_not_constant() {
    rejects(
        "FE407",
        &format!(
            "{RST}always_ff @(posedge clk or negedge rst_n) if (!rst_n) y <= a; else y <= a;\nendmodule"
        ),
    );
}

#[test]
fn fe408_reset_as_data() {
    rejects(
        "FE408",
        &format!(
            "{RST}always_ff @(posedge clk or negedge rst_n) if (!rst_n) y <= '0; else y <= a & {{8{{rst_n}}}};\nendmodule"
        ),
    );
}

#[test]
fn fe409_declared_reset_not_a_port() {
    let cfg = DesignConfig {
        reset: Some("srst".into()),
        reset_async: Some(false),
        ..Default::default()
    };
    let r = elab_cfg(&m("always_ff @(posedge clk) y <= a;"), &cfg);
    assert!(
        r.error_codes().iter().any(|c| c == "FE409"),
        "{:?}",
        r.error_codes()
    );
}

/// A declared synchronous reset is a reset or an error, never plain logic.
#[test]
fn fe410_declared_sync_reset_is_not_the_outermost_test() {
    let cfg = DesignConfig {
        reset: Some("rst".into()),
        reset_async: Some(false),
        ..Default::default()
    };
    let module = |body: &str| {
        format!(
            "module t(input logic clk, input logic rst, input logic en, input logic [7:0] a, output logic [7:0] y);\nalways_ff @(posedge clk) {body}\nendmodule"
        )
    };
    for body in [
        "if (en) begin if (rst) y <= '0; else y <= a; end",
        "if (rst || en) y <= '0; else y <= a;",
        "begin y <= a; if (rst) y <= '0; end",
        "y <= a & {8{rst}};",
    ] {
        let r = elab_cfg(&module(body), &cfg);
        assert!(
            r.error_codes().iter().all(|c| c == "FE410") && r.has_errors,
            "{body}: {}",
            r.render_diagnostics()
        );
        assert!(
            r.render_diagnostics().contains(
                "declared reset 'rst' must be tested by the outermost 'if' of the process"
            )
        );
        // Without the declaration it is ordinary logic.
        accepts(&module(body));
    }
    // The required shape, and a process that does not use the reset.
    for body in ["if (rst) y <= '0; else if (en) y <= a;", "if (en) y <= a;"] {
        let r = elab_cfg(&module(body), &cfg);
        assert!(!r.has_errors, "{body}: {}", r.render_diagnostics());
    }
}

#[test]
fn fe411_config_async_reset_missing() {
    let cfg = DesignConfig {
        reset: Some("en".into()),
        reset_async: Some(true),
        ..Default::default()
    };
    let r = elab_cfg(&m("always_ff @(posedge clk) y <= a;"), &cfg);
    assert!(
        r.error_codes().iter().any(|c| c == "FE411"),
        "{:?}",
        r.error_codes()
    );
}

#[test]
fn fe412_unreset_register_in_reset_process() {
    rejects(
        "FE412",
        "module t(input logic clk, input logic rst_n, input logic [7:0] a, output logic [7:0] y, output logic [7:0] z);\nalways_ff @(posedge clk or negedge rst_n) if (!rst_n) y <= '0; else begin y <= a; z <= a; end\nendmodule",
    );
}

// -------------------------------------------------------------------------
// FE5xx: memories
// -------------------------------------------------------------------------

const MEM: &str = "module t(input logic clk, input logic [3:0] wa, input logic [3:0] ra, input logic [7:0] d, input logic we, output logic [7:0] q);\nlogic [7:0] mem [16];\n";

#[test]
fn fe501_two_writing_processes() {
    rejects(
        "FE501",
        &format!(
            "{MEM}always_ff @(posedge clk) if (we) mem[wa] <= d;\nalways_ff @(posedge clk) if (!we) mem[ra] <= d;\nalways_ff @(posedge clk) q <= mem[ra];\nendmodule"
        ),
    );
}

#[test]
fn fe502_memory_in_a_reset_process() {
    rejects(
        "FE502",
        "module t(input logic clk, input logic rst_n, input logic [3:0] wa, input logic [7:0] d, output logic [7:0] q);\nlogic [7:0] mem [16];\nalways_ff @(posedge clk or negedge rst_n) if (!rst_n) q <= '0; else begin q <= d; mem[wa] <= d; end\nendmodule",
    );
}

#[test]
fn fe503_combinational_memory_read() {
    rejects(
        "FE503",
        &format!(
            "{MEM}always_ff @(posedge clk) if (we) mem[wa] <= d;\nassign q = mem[ra];\nendmodule"
        ),
    );
}

#[test]
fn memory_import_reads_old_contents() {
    // Read-first: a read and a write of the same address in one cycle see
    // the old word.
    let src = format!(
        "{MEM}always_ff @(posedge clk) begin if (we) mem[wa] <= d; q <= mem[ra]; end\nendmodule"
    );
    let r = accepts(&src);
    let flat = r.flat.unwrap();
    assert_eq!(flat.mems.len(), 1);
    let mut sim = Sim::new(&flat);
    let (set, step) = (Sim::set, Sim::step);
    set(&mut sim, "we", 1);
    set(&mut sim, "wa", 3);
    set(&mut sim, "d", 0x11);
    step(&mut sim);
    set(&mut sim, "ra", 3);
    set(&mut sim, "d", 0x22);
    step(&mut sim); // writes 0x22, reads the old 0x11
    assert_eq!(sim.get("q").unwrap().to_u64(), 0x11);
    set(&mut sim, "we", 0);
    step(&mut sim);
    assert_eq!(sim.get("q").unwrap().to_u64(), 0x22);
}

// -------------------------------------------------------------------------
// FE6xx: elaboration and hierarchy
// -------------------------------------------------------------------------

#[test]
fn fe601_parameter_not_constant() {
    rejects(
        "FE601",
        "module t #(parameter int N = M) (input logic a, output logic y); assign y = a; endmodule",
    );
}

#[test]
fn fe602_endless_generate_loop() {
    rejects(
        "FE602",
        &m("for (genvar i = 0; i >= 0; i++) begin : g end assign y = a;"),
    );
}

#[test]
fn fe603_two_tops() {
    rejects(
        "FE603",
        "module a(input logic x, output logic y); assign y = x; endmodule\nmodule b(input logic x, output logic y); assign y = x; endmodule",
    );
}

#[test]
fn fe604_undefined_module() {
    rejects("FE604", &m("missing u(.a(a)); assign y = a;"));
}

#[test]
fn fe605_recursion() {
    rejects(
        "FE605",
        "module top(input logic a, output logic y); m u(.a(a), .y(y)); endmodule\nmodule m(input logic a, output logic y); m u(.a(a), .y(y)); endmodule",
    );
}

#[test]
fn fe606_unconnected_input() {
    rejects(
        "FE606",
        "module c(input logic a, output logic y); assign y = a; endmodule\nmodule t(input logic a, output logic y); c u(.y(y)); endmodule",
    );
}

// -------------------------------------------------------------------------
// FE7xx: widths and literals
// -------------------------------------------------------------------------

#[test]
fn fe701_constant_select_out_of_range() {
    rejects("FE701", &m("assign y = {7'b0, a[9]};"));
}

#[test]
fn fe702_literal_too_wide() {
    rejects("FE702", &m("assign y = a + 4'h1F;"));
}

#[test]
fn fe703_zero_width() {
    rejects("FE703", &m("logic [7:0] mm [0]; assign y = a;"));
}

// -------------------------------------------------------------------------
// Semantics
// -------------------------------------------------------------------------

/// Evaluate a combinational module for inputs; returns output `y`.
fn eval(src: &str, inputs: &[(&str, u64)]) -> u64 {
    let r = accepts(src);
    let flat = r.flat.unwrap();
    let mut sim = Sim::new(&flat);
    for (k, v) in inputs {
        sim.set(k, *v);
    }
    sim.get("y").unwrap().to_u64()
}

#[test]
fn operator_precedence_is_ieee() {
    // sv-parser does not apply precedence; the converter must.
    let src = "module t(input logic [7:0] a, input logic [7:0] b, input logic [7:0] c, output logic [7:0] y); assign y = a + b * c; endmodule";
    assert_eq!(eval(src, &[("a", 1), ("b", 2), ("c", 3)]), 7);
    let src = "module t(input logic [7:0] a, input logic [7:0] b, input logic [7:0] c, output logic [7:0] y); assign y = a - b - c; endmodule";
    assert_eq!(eval(src, &[("a", 10), ("b", 3), ("c", 2)]), 5);
    let src = "module t(input logic [7:0] a, input logic [7:0] b, output logic y); assign y = a == 1 || b == 2 && a == 3; endmodule";
    assert_eq!(eval(src, &[("a", 1), ("b", 0)]), 1);
    let src = "module t(input logic [7:0] a, input logic s, output logic [7:0] y); assign y = s ? a + 1 : a - 1; endmodule";
    assert_eq!(eval(src, &[("a", 5), ("s", 0)]), 4);
    let src = "module t(input logic [7:0] a, output logic [7:0] y); assign y = a == 5 ? 8'd1 : a == 6 ? 8'd2 : 8'd3; endmodule";
    assert_eq!(eval(src, &[("a", 6)]), 2);
}

#[test]
fn widths_extend_before_the_operation() {
    // 8-bit + 8-bit into 9 bits keeps the carry (context-determined, §11.6).
    let src = "module t(input logic [7:0] a, input logic [7:0] b, output logic [8:0] y); assign y = a + b; endmodule";
    assert_eq!(eval(src, &[("a", 0xff), ("b", 1)]), 0x100);
    // Signed extension only when every operand is signed (§11.8).
    let src = "module t(input logic signed [3:0] a, output logic signed [7:0] y); assign y = a; endmodule";
    assert_eq!(eval(src, &[("a", 0xf)]), 0xff);
    let src = "module t(input logic signed [3:0] a, input logic [3:0] b, output logic [7:0] y); assign y = a + b; endmodule";
    assert_eq!(eval(src, &[("a", 0xf), ("b", 0)]), 0x0f);
}

#[test]
fn self_determined_index_wraps() {
    // R4's `bit_idx + 3'd1` is a 3-bit sum: 7 + 1 selects bit 0.
    let src = "module t(input logic [7:0] a, input logic [2:0] i, output logic y); assign y = a[i + 3'd1]; endmodule";
    assert_eq!(eval(src, &[("a", 0b0000_0001), ("i", 7)]), 1);
}

#[test]
fn shifts_saturate_and_sign_fill() {
    let src = "module t(input logic [7:0] a, input logic [15:0] s, output logic [7:0] y); assign y = a << s; endmodule";
    assert_eq!(eval(src, &[("a", 0xff), ("s", 0x100)]), 0);
    let src = "module t(input logic [7:0] a, input logic [3:0] s, output logic [7:0] y); assign y = $signed(a) >>> s; endmodule";
    assert_eq!(eval(src, &[("a", 0x80), ("s", 9)]), 0xff);
    let src = "module t(input logic [7:0] a, input logic [3:0] s, output logic [7:0] y); assign y = a >>> s; endmodule";
    assert_eq!(
        eval(src, &[("a", 0x80), ("s", 1)]),
        0x40,
        ">>> is logical for unsigned operands"
    );
}

#[test]
fn signed_compare_and_casts() {
    let src = "module t(input logic [7:0] a, input logic [7:0] b, output logic [7:0] y); assign y = 8'($signed(a) < $signed(b)); endmodule";
    assert_eq!(eval(src, &[("a", 0xff), ("b", 1)]), 1);
    let src = "module t(input logic [7:0] a, input logic [7:0] b, output logic [7:0] y); assign y = 8'(a < b); endmodule";
    assert_eq!(eval(src, &[("a", 0xff), ("b", 1)]), 0);
    let src = "module t(input logic [11:0] a, output logic [31:0] y); assign y = 32'($signed(a)); endmodule";
    assert_eq!(eval(src, &[("a", 0x800)]), 0xffff_f800);
}

#[test]
fn case_is_first_match_and_casez_masks() {
    let src = "module t(input logic [1:0] s, output logic [7:0] y); always_comb case (s) 2'd1, 2'd3: y = 8'd10; 2'd1: y = 8'd20; default: y = 8'd30; endcase endmodule";
    assert_eq!(eval(src, &[("s", 1)]), 10);
    assert_eq!(eval(src, &[("s", 2)]), 30);
    let src = "module t(input logic [3:0] s, output logic [7:0] y); always_comb casez (s) 4'b1???: y = 8'd1; 4'b01??: y = 8'd2; default: y = 8'd3; endcase endmodule";
    assert_eq!(eval(src, &[("s", 0b1010)]), 1);
    assert_eq!(eval(src, &[("s", 0b0110)]), 2);
    assert_eq!(eval(src, &[("s", 0b0010)]), 3);
}

#[test]
fn generate_and_parameters() {
    let src = "module t #(parameter int N = 4) (input logic [N-1:0] a, output logic [N-1:0] y);\nfor (genvar i = 0; i < N; i++) begin : g assign y[i] = a[N-1-i]; end\nendmodule";
    // A continuous assignment to part of a vector is a v1 limitation.
    let r = elab(src);
    assert!(r.error_codes().iter().any(|c| c == "FE100"));
    let src = "module t #(parameter int N = 4) (input logic [N-1:0] a, output logic [N-1:0] y);\nlogic b [N];\nfor (genvar i = 0; i < N; i++) begin : g assign b[i] = a[N-1-i]; end\nalways_comb begin y = '0; y[0] = b[0]; y[1] = b[1]; y[2] = b[2]; y[3] = b[3]; end\nendmodule";
    assert_eq!(eval(src, &[("a", 0b0001)]), 0b1000);
}

#[test]
fn instance_parameters_and_hierarchy() {
    let src = "module add #(parameter int W = 4) (input logic [W-1:0] a, input logic [W-1:0] b, output logic [W-1:0] s); assign s = a + b; endmodule\nmodule t(input logic [7:0] a, output logic [7:0] y); add #(.W(8)) u(.a(a), .b(8'd3), .s(y)); endmodule";
    assert_eq!(eval(src, &[("a", 0xfe)]), 0x01);
}

#[test]
fn wide_literals_are_exact() {
    let src = "module t(output logic [71:0] y); assign y = 72'hFF_0000_0000_0000_0001; endmodule";
    let r = accepts(src);
    let flat = r.flat.unwrap();
    let sim = Sim::new(&flat);
    let v = sim.get("y").unwrap();
    assert_eq!(v.bw(), 72);
    assert_eq!(
        v.to_string_unsigned(16).to_lowercase(),
        "ff0000000000000001"
    );
}

#[test]
fn diagnostics_do_not_depend_on_thread_count() {
    let src = &m("assign y = undeclared; logic [7:0] q; assign q = other;");
    let one = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
        .install(|| elab(src).render_diagnostics());
    let many = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap()
        .install(|| elab(src).render_diagnostics());
    assert_eq!(one, many);
    assert!(one.contains("FE107"));
}
