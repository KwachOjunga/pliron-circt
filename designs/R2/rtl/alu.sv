// R2: WIDTH-bit ALU with a registered result and no reset.
//
// At every rising edge of clk, result := f(op, a, b), where f is:
//   0 ADD   a + b                   (mod 2^WIDTH)
//   1 SUB   a - b                   (mod 2^WIDTH)
//   2 AND   a & b
//   3 OR    a | b
//   4 XOR   a ^ b
//   5 SLL   a << b[S-1:0]           S = log2(WIDTH)
//   6 SRL   a >> b[S-1:0]           logical
//   7 SRA   a >>> b[S-1:0]          arithmetic (a is signed)
//   8 SLT   signed(a) < signed(b)   result is 0 or 1
//   9 SLTU  a < b                   result is 0 or 1
//  10 EQ    a == b                  result is 0 or 1
//  11..15   0
// The register has no reset: its value before the first edge is undefined.
module alu #(
    parameter int WIDTH = 16
) (
    input  logic             clk,
    input  logic [      3:0] op,
    input  logic [WIDTH-1:0] a,
    input  logic [WIDTH-1:0] b,
    output logic [WIDTH-1:0] result
);
  localparam int S = $clog2(WIDTH);

  logic [S-1:0] shamt;
  logic [WIDTH-1:0] next;

  assign shamt = b[S-1:0];

  always_comb begin
    unique case (op)
      4'd0:    next = a + b;
      4'd1:    next = a - b;
      4'd2:    next = a & b;
      4'd3:    next = a | b;
      4'd4:    next = a ^ b;
      4'd5:    next = a << shamt;
      4'd6:    next = a >> shamt;
      4'd7:    next = WIDTH'($signed(a) >>> shamt);
      4'd8:    next = WIDTH'($signed(a) < $signed(b));
      4'd9:    next = WIDTH'(a < b);
      4'd10:   next = WIDTH'(a == b);
      default: next = '0;
    endcase
  end

  always_ff @(posedge clk) begin
    result <= next;
  end
endmodule
