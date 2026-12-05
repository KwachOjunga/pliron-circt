// Code outside the subset is rejected with a code and a location; nothing
// is silently dropped. Every error of a pass is reported, so this file gives
// two:
//
//   FE304  inferred latch: 'y' is not assigned on every path
//   FE403  falling-edge clock 'clk' is not supported in v1
//
//   cargo run -p v-parser -- v-parser/examples/errors/rejected.sv
module rejected (
    input  logic       clk,
    input  logic       en,
    input  logic [3:0] a,
    input  logic [3:0] b,
    output logic [3:0] y,
    output logic [3:0] q
);
  always_comb if (en) y = a;  // no else: y would keep its value (a latch)

  always_ff @(negedge clk) q <= a;
endmodule
