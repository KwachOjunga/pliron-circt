// Unsigned saturating adder. Lives in a library directory: v-parser loads it
// only because `accumulator` instantiates it (-y lib).
module sat_add #(
    parameter int W = 8
) (
    input  logic [W-1:0] a,
    input  logic [W-1:0] b,
    output logic [W-1:0] y,
    output logic         ovf
);
  logic [W:0] wide;
  assign wide = a + b;  // context-determined: W+1 bits, keeps the carry
  assign ovf  = wide[W];
  assign y    = ovf ? '1 : wide[W-1:0];
endmodule
