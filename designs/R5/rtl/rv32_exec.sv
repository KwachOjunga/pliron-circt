// R5: RV32I integer execute datapath with a register file.
//
// One instruction may arrive per cycle (instr_valid). Supported instructions,
// decoded from the RV32I base encoding:
//   OP      (opcode 0110011): ADD SUB SLL SLT SLTU XOR SRL SRA OR AND
//   OP-IMM  (opcode 0010011): ADDI SLTI SLTIU XORI ORI ANDI SLLI SRLI SRAI
//   LUI     (opcode 0110111)
// At the rising edge after a valid, supported instruction:
//   regs[rd] := result   (writes to x0 are discarded; x0 reads as 0)
//   wb_valid := 1, wb_rd := rd, wb_data := result
// For any other cycle (no valid instruction, or an unsupported opcode), no
// register is written and wb_valid := 0. Operands are read from the register
// file before the edge, so an instruction sees every earlier instruction's
// result. rst is synchronous and active high, and clears every register and
// wb_valid.
module rv32_exec #(
    parameter int XLEN  = 32,
    parameter int NREGS = 32
) (
    input  logic            clk,
    input  logic            rst,
    input  logic            instr_valid,
    input  logic [    31:0] instr,
    output logic            wb_valid,
    output logic [     4:0] wb_rd,
    output logic [XLEN-1:0] wb_data
);
  localparam logic [6:0] OP = 7'b0110011, OP_IMM = 7'b0010011, LUI = 7'b0110111;

  logic [6:0] opcode;
  logic [4:0] rd, rs1, rs2;
  logic [2:0] funct3;
  logic alt;
  logic [XLEN-1:0] imm_i, imm_u, rs1_val, rs2_val, alu_b, alu_y, result;
  logic [3:0] alu_op;
  logic supported, we;

  assign opcode = instr[6:0];
  assign rd = instr[11:7];
  assign funct3 = instr[14:12];
  assign rs1 = instr[19:15];
  assign rs2 = instr[24:20];
  assign imm_i = XLEN'($signed(instr[31:20]));
  assign imm_u = XLEN'({instr[31:12], 12'b0});

  // OP uses bit 30 for SUB and SRA. OP-IMM uses it only for SRAI: ADDI has
  // no subtract form.
  assign alt = instr[30] && (opcode == OP || funct3 == 3'b101);
  assign alu_op = {alt, funct3};
  assign alu_b = opcode == OP ? rs2_val : imm_i;

  rv32_alu #(.XLEN(XLEN)) u_alu (.op(alu_op), .a(rs1_val), .b(alu_b), .y(alu_y));

  assign supported = opcode == OP || opcode == OP_IMM || opcode == LUI;
  assign result = opcode == LUI ? imm_u : alu_y;
  assign we = instr_valid && supported;

  // Register file: x0 is hard-wired to zero, x1..x(NREGS-1) are registers.
  logic [XLEN-1:0] regs[NREGS];
  assign regs[0] = '0;

  for (genvar i = 1; i < NREGS; i++) begin : g_reg
    always_ff @(posedge clk) begin
      if (rst) begin
        regs[i] <= '0;
      end else if (we && rd == 5'(i)) begin
        regs[i] <= result;
      end
    end
  end

  assign rs1_val = regs[rs1];
  assign rs2_val = regs[rs2];

  always_ff @(posedge clk) begin
    if (rst) begin
      wb_valid <= 1'b0;
    end else begin
      wb_valid <= we;
      if (we) begin
        wb_rd   <= rd;
        wb_data <= result;
      end
    end
  end
endmodule
