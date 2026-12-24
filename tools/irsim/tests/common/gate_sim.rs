//! Gate-level simulation: the finished layout, with the delay of each cell and each wire,
//! must do what the source RTL does.
//!
//! OpenSTA writes the delays of one corner as SDF. Icarus Verilog simulates the netlist
//! with the models of the PDK and these delays, and replays a trace that Verilator wrote
//! from the source and its testbench. (Verilator itself knows no delays of cells.)
//!
//! The ports keep to the constraints: with a period of T, an input changes T/5 after a
//! clock edge, and an output is read T/5 before the next one.
//!
//! Icarus has four states. An output bit can be X only until it is known for the first
//! time: a register without a reset has no value before its first write.

use super::flow::Flow;
use super::tools::Tools;
use super::{designs, env};
use std::collections::HashMap;
use std::fmt::Write;
use std::process::Command;

/// What a replay found.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Cycles in which an output was wrong.
    pub wrong: usize,
    /// Output bits that were X in every cycle.
    pub never_known: usize,
    /// Setup, hold, recovery, removal and pulse-width checks of the cells that failed.
    pub violations: usize,
    /// The first messages about them.
    pub first: String,
}

pub struct GateSim<'a> {
    pub flow: &'a Flow,
    pub tools: &'a Tools,
    pub design: &'a str,
    pub top: &'a str,
    pub clock: &'a str,
    /// Verilator's trace of the source.
    pub trace: String,
}

/// Verilator's trace of the source of `design`, with its own testbench.
pub fn source_trace(tools: &Tools, design: &str, cycles: usize) -> String {
    let trace = tools.dir.join("source.trace");
    let out = Command::new("make")
        .arg("-C")
        .arg(designs())
        .arg(format!("trace-{design}"))
        .arg(format!("CYCLES={cycles}"))
        .arg(format!("SEED={}", env("G1_SEED", "1")))
        .arg(format!("TRACE={}", trace.display()))
        .arg(format!("BUILD={}", tools.dir.join("source").display()))
        .arg(format!("VERILATOR={}", tools.verilator))
        // Other designs may be built at the same time.
        .arg("JOBS=1")
        .output()
        .expect("run make");
    let text = [out.stdout, out.stderr].concat();
    let text = String::from_utf8_lossy(&text);
    assert!(out.status.success(), "make trace-{design} failed:\n{text}");
    std::fs::read_to_string(&trace).expect("the trace")
}

struct Port {
    name: String,
    width: usize,
    input: bool,
}

/// The ports that the module `top` declares in a netlist of OpenROAD.
fn ports(netlist: &str, top: &str) -> Vec<Port> {
    let start = netlist.find(&format!("module {top} "));
    let body = &netlist[start.expect("the module")..];
    let body = &body[..body.find("endmodule").expect("its end")];
    let mut ports = Vec::new();
    for line in body.lines() {
        let words: Vec<&str> = line.trim_end_matches(';').split_whitespace().collect();
        let (input, range, name) = match words[..] {
            ["input", name] => (true, "[0:0]", name),
            ["output", name] => (false, "[0:0]", name),
            ["input", range, name] => (true, range, name),
            ["output", range, name] => (false, range, name),
            _ => continue,
        };
        let high = range.trim_start_matches('[').split(':').next();
        let high: usize = high.expect("a range").parse().expect("a number");
        let name = name.to_string();
        ports.push(Port {
            name,
            width: high + 1,
            input,
        });
    }
    ports
}

/// `hex` in binary, with exactly `width` digits.
fn bits(hex: &str, width: usize) -> String {
    let digit = |c: char| format!("{:04b}", c.to_digit(16).expect("a digit"));
    let all: String = hex.chars().map(digit).collect();
    let all = format!("{all:0>width$}");
    let (above, value) = all.split_at(all.len() - width);
    assert!(!above.contains('1'), "{hex} has more than {width} bits");
    value.to_string()
}

impl GateSim<'_> {
    /// Write the final netlist, and its delays at `corner`.
    pub fn delays(&self, corner: &str) {
        let top = self.top;
        let base = format!("work/results/sky130hd/{top}/base/6_final");
        // The netlist comes from the database too: it has the names that are in the SDF.
        let script = format!(
            r#"read_liberty $::env(PDK_ROOT)/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__{corner}.lib
read_db {base}.odb
read_sdc {top}.sdc
set_propagated_clock [all_clocks]
read_spef {base}.spef
write_sdf -divider . -include_typ gate-{corner}.sdf
write_verilog gate-{corner}.v
puts "== end"
"#
        );
        let file = format!("sdf-{corner}.tcl");
        std::fs::write(self.tools.dir.join(&file), script).expect("write the script");
        let text = self.flow.run(
            &self.tools.dir,
            &format!("openroad -no_splash -exit {file}"),
        );
        assert!(text.contains("== end"), "OpenSTA stopped early:\n{text}");
    }

    /// One line of bits for each cycle, the inputs and then the outputs.
    fn vectors(&self, ports: &[Port]) -> String {
        let mut text = String::new();
        // The testbench of R4 connects `tx` to `rx`, so `rx` is not in its trace.
        // An idle line is 1.
        let mut tx = "1".to_string();
        for line in self.trace.lines() {
            let pairs = line.split_whitespace().skip(1);
            let mut values: HashMap<&str, &str> =
                pairs.map(|p| p.split_once('=').expect("a value")).collect();
            if self.design == "R4" {
                values.insert("rx", &tx);
            }
            for port in ports {
                let value = values.get(port.name.as_str());
                let value = value.unwrap_or_else(|| panic!("no {} in the trace", port.name));
                text += &bits(value, port.width);
            }
            text.push('\n');
            tx = values.get("tx").unwrap_or(&"1").to_string();
        }
        text
    }

    /// Replay the trace with the delays at `corner` and a clock period of `period` ns.
    pub fn replay(&self, corner: &str, period: f64) -> Outcome {
        let dir = &self.tools.dir;
        let netlist = format!("gate-{corner}.v");
        let text = std::fs::read_to_string(dir.join(&netlist)).expect("the netlist");
        let mut ports = ports(&text, self.top);
        ports.retain(|p| p.name != self.clock);
        ports.sort_by_key(|p| !p.input);
        let width = |input: bool| -> usize {
            let some = ports.iter().filter(|p| p.input == input);
            some.map(|p| p.width).sum()
        };
        let (ins, outs) = (width(true), width(false));
        let name = format!("replay-{corner}-{period:.3}");
        std::fs::write(dir.join(format!("{name}.bits")), self.vectors(&ports)).expect("write");

        let mut pins = format!(".{0}(clk)", self.clock);
        let mut at = ins + outs;
        for port in &ports {
            let signal = if port.input { "in" } else { "out" };
            let high = if port.input { at - outs } else { at } - 1;
            write!(pins, ", .{}({signal}[{high} -: {}])", port.name, port.width).expect("text");
            at -= port.width;
        }
        let bench = format!(
            r#"`timescale 1ns/1ps
module bench;
  localparam real T = {period:.3};
  localparam integer CYCLES = {cycles};
  localparam integer OUTS = {outs};
  reg [{all}:0] vectors [0:CYCLES-1];
  reg clk = 0;
  reg [{ins}-1:0] in;
  wire [{outs}-1:0] out;
  reg [{outs}-1:0] want, known = 0;
  integer i, j, b, wrong = 0;
  {top} dut({pins});
  initial $sdf_annotate("gate-{corner}.sdf", dut);
  initial $readmemb("{name}.bits", vectors);
  // The clock edge of cycle n is at (n + 1) * T.
  initial forever begin #(T / 2) clk = 0; #(T / 2) clk = 1; end
  initial begin
    #(T / 5);
    for (i = 0; i < CYCLES; i = i + 1) begin
      in = vectors[i][{all} -: {ins}];
      #(T);
    end
  end
  initial begin
    #(T + T - T / 5);
    for (j = 0; j < CYCLES; j = j + 1) begin
      want = vectors[j][{outs}-1:0];
      for (b = 0; b < OUTS; b = b + 1) if (out[b] === 1'b0 || out[b] === 1'b1) known[b] = 1;
      if (((out ^ want) & known) !== 0) begin
        wrong = wrong + 1;
        if (wrong <= 3) $display("cycle %0d: %b, expected %b", j, out, want);
      end
      #(T);
    end
    $display("== %0d cycles, %0d wrong, never known: %b", CYCLES, wrong, ~known);
    $finish;
  end
endmodule
"#,
            cycles = self.trace.lines().count(),
            all = ins + outs - 1,
            top = self.top,
        );
        std::fs::write(dir.join(format!("{name}.v")), bench).expect("write the testbench");

        // The slow corner has the largest delay of each range, and the fast one the least.
        let range = if corner.starts_with("ff") {
            "-Tmin"
        } else {
            "-Tmax"
        };
        let models = self.tools.models();
        let out = Command::new(&self.tools.iverilog)
            .args(["-g2012", "-gspecify", "-ginterconnect", range])
            .args(["-s", "bench", "-o"])
            .arg(format!("{name}.vvp"))
            .arg(format!("{name}.v"))
            .arg(&netlist)
            .arg(models.join("primitives.v"))
            .arg(models.join("sky130_fd_sc_hd.v"))
            .current_dir(dir)
            .output()
            .expect("run Icarus Verilog");
        let text = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "Icarus Verilog failed:\n{text}");
        let text = self
            .tools
            .run(&self.tools.vvp, &["-n"], &format!("{name}.vvp"));
        std::fs::write(dir.join(format!("{name}.log")), &text).expect("write the log");

        let end = text.lines().find_map(|l| l.strip_prefix("== "));
        let end = end.unwrap_or_else(|| panic!("the simulation stopped early:\n{text}"));
        let wrong = end.split(", ").find_map(|p| p.strip_suffix(" wrong"));
        let wrong = wrong.expect("a count").parse().expect("a number");
        let unknown = end.rsplit(' ').next().expect("the bits");
        let bad = |l: &&str| l.starts_with("Timing violation") || l.starts_with("cycle ");
        Outcome {
            wrong,
            never_known: unknown.matches('1').count(),
            violations: text.matches("Timing violation").count(),
            first: text
                .lines()
                .filter(bad)
                .take(4)
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }
}
