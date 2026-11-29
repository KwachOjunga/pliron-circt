// RV32I integer ALU (combinational).
//
// op selects the operation, using funct3 plus the "alternate" bit (bit 30 of
// the instruction, which picks SUB and SRA):
//   {alt, funct3}: 0_000 ADD  1_000 SUB  0_001 SLL  0_010 SLT  0_011 SLTU
//                  0_100 XOR  0_101 SRL  1_101 SRA  0_110 OR   0_111 AND
// Any other value gives 0. Shifts use the low log2(XLEN) bits of b.
module rv32_alu #(
    parameter int XLEN = 32
) (
    input  logic [     3:0] op,
    input  logic [XLEN-1:0] a,
    input  logic [XLEN-1:0] b,
    output logic [XLEN-1:0] y
);
  localparam int S = $clog2(XLEN);

  logic [S-1:0] shamt;
  assign shamt = b[S-1:0];

  always_comb begin
    unique case (op)
      4'b0_000: y = a + b;
      4'b1_000: y = a - b;
      4'b0_001: y = a << shamt;
      4'b0_010: y = XLEN'($signed(a) < $signed(b));
      4'b0_011: y = XLEN'(a < b);
      4'b0_100: y = a ^ b;
      4'b0_101: y = a >> shamt;
      4'b1_101: y = XLEN'($signed(a) >>> shamt);
      4'b0_110: y = a | b;
      4'b0_111: y = a & b;
      default:  y = '0;
    endcase
  end
endmodule
