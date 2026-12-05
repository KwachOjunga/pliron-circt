// Some constructs are rejected while parsing, before elaboration. When that
// happens, the pipeline stops there, so elaboration errors (such as the latch
// below) only appear once these are fixed. Expected now:
//
//   FE204  '===' compares x/z and is not supported in synthesizable code
//   FE106  delay '#1' is not supported
//
//   cargo run -p v-parser -- v-parser/examples/errors/parse_stage.sv
module parse_stage (
    input  logic       en,
    input  logic [3:0] a,
    input  logic [3:0] b,
    output logic       same,
    output logic [3:0] y,
    output logic [3:0] z
);
  assign same = (a === b);
  assign #1 z = a;
  always_comb if (en) y = a;
endmodule
