// The smallest useful example: one file, one module.
//
// A WIDTH-bit counter with a synchronous, active-high reset that has
// priority over the enable. Run with the reset declared, so it becomes a
// `seq.firreg` with a synchronous reset:
//
//   cargo run -p v-parser -- --reset rst --reset-kind sync v-parser/examples/counter/counter.sv
module counter #(
    parameter int WIDTH = 4
) (
    input  logic             clk,
    input  logic             rst,
    input  logic             en,
    output logic [WIDTH-1:0] count,
    output logic             wrap
);
  always_ff @(posedge clk) begin
    if (rst) count <= '0;
    else if (en) count <= count + WIDTH'(1);
  end

  // Combinational: 1 in the cycle the counter is about to wrap.
  assign wrap = en && (count == '1);
endmodule
