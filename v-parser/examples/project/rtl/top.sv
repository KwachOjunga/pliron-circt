// A small multi-file project: `top` instantiates `accumulator` (in
// accum.sv, listed in files.f) and `sat_add` (found in lib/ with -y).
//
//   cargo run -p v-parser -- -f v-parser/examples/project/files.f -y v-parser/examples/project/lib
module top (
    input  logic       clk,
    input  logic       rst_n,
    input  logic       valid,
    input  logic [7:0] sample,
    output logic [7:0] total,
    output logic       saturated
);
  accumulator #(.W(8)) u_acc (
      .clk,
      .rst_n,
      .valid,
      .sample,
      .total,
      .saturated
  );
endmodule
