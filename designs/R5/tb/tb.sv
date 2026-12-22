// R5 testbench: random RV32I OP / OP-IMM / LUI instructions (plus some
// unsupported opcodes and idle cycles) against an architectural model.
module tb;
  localparam int CYCLES = 20000;

  logic clk;
  logic rst, instr_valid, wb_valid;
  logic [31:0] instr, wb_data;
  logic [4:0] wb_rd;

  rv32_exec dut (.*);

  initial begin
    clk = 1'b0;
    forever #5 clk = ~clk;
  end

  int unsigned regs[32];

  function automatic int unsigned alu(logic [3:0] op, int unsigned a, int unsigned b);
    int unsigned sh = b & 31;
    case (op)
      4'b0_000: return a + b;
      4'b1_000: return a - b;
      4'b0_001: return a << sh;
      4'b0_010: return int'(a) < int'(b) ? 1 : 0;
      4'b0_011: return a < b ? 1 : 0;
      4'b0_100: return a ^ b;
      4'b0_101: return a >> sh;
      4'b1_101: return int'(int'(a) >>> sh);
      4'b0_110: return a | b;
      4'b0_111: return a & b;
      default: return 0;
    endcase
  endfunction

  // Build a random instruction. Small register numbers are favoured, so
  // results are reused as operands often.
  function automatic logic [31:0] random_instr();
    logic [4:0] rd = 5'($urandom_range(7)), rs1 = 5'($urandom_range(7)), rs2 = 5'($urandom_range(7));
    logic [2:0] f3 = 3'($urandom_range(7));
    logic [11:0] imm = 12'($urandom);
    logic [19:0] uimm = 20'($urandom);
    case ($urandom_range(9))
      0, 1, 2, 3: begin  // OP; only SUB and SRA may set bit 30
        logic alt = (f3 == 3'b000 || f3 == 3'b101) ? 1'($urandom_range(1)) : 1'b0;
        return {1'b0, alt, 5'b0, rs2, rs1, f3, rd, 7'b0110011};
      end
      4, 5, 6: begin  // OP-IMM; shifts encode shamt in imm[4:0]
        if (f3 == 3'b001) imm = {7'b0, imm[4:0]};
        if (f3 == 3'b101) imm = {1'b0, 1'($urandom_range(1)), 5'b0, imm[4:0]};
        return {imm, rs1, f3, rd, 7'b0010011};
      end
      7: return {uimm, rd, 7'b0110111};  // LUI
      default: return {25'($urandom), 7'b1110011};  // SYSTEM: unsupported
    endcase
  endfunction

  int unsigned seed;
  int cycles;
  string trace_path;
  int fd;
  logic exp_valid;
  logic [4:0] exp_rd;
  int unsigned exp_data, a, b;
  logic [6:0] opcode;
  logic [2:0] funct3;
  int writes;

  initial begin
    if (!$value$plusargs("seed=%d", seed)) seed = 1;
    if (!$value$plusargs("trace=%s", trace_path)) trace_path = "trace.txt";
    if (!$value$plusargs("cycles=%d", cycles)) cycles = CYCLES;
    void'($urandom(seed));
    fd = $fopen(trace_path, "w");
    if (fd == 0) $fatal(1, "cannot open trace file %s", trace_path);

    writes = 0;
    for (int cycle = 0; cycle < cycles; cycle++) begin
      @(negedge clk);
      rst = (cycle == 0) || ($urandom_range(4999) == 0);
      instr_valid = $urandom_range(7) != 0;
      instr = random_instr();

      // Architectural model, on the state before the edge.
      exp_valid = 1'b0;
      opcode = instr[6:0];
      funct3 = instr[14:12];
      if (rst) begin
        foreach (regs[i]) regs[i] = 0;
      end else if (instr_valid && (opcode == 7'b0110011 || opcode == 7'b0010011 || opcode == 7'b0110111)) begin
        a = regs[instr[19:15]];
        if (opcode == 7'b0110011) begin
          b = regs[instr[24:20]];
          exp_data = alu({instr[30], funct3}, a, b);
        end else if (opcode == 7'b0010011) begin
          b = int'($signed(instr[31:20]));
          exp_data = alu({funct3 == 3'b101 ? instr[30] : 1'b0, funct3}, a, b);
        end else begin
          exp_data = {instr[31:12], 12'b0};
        end
        exp_valid = 1'b1;
        exp_rd = instr[11:7];
        if (exp_rd != 0) regs[exp_rd] = exp_data;
        writes++;
      end

      @(posedge clk);
      #1;
      $fdisplay(fd, "%0d rst=%0h instr_valid=%0h instr=%0h wb_valid=%0h wb_rd=%0h wb_data=%0h", cycle,
                rst, instr_valid, instr, wb_valid, wb_rd, wb_data);
      if (wb_valid !== exp_valid) $fatal(1, "cycle %0d: wb_valid=%0b, expected %0b", cycle,
                                         wb_valid, exp_valid);
      if (exp_valid && (wb_rd !== exp_rd || wb_data !== exp_data)) begin
        $fatal(1, "cycle %0d: instr %08h wrote x%0d=%08h, expected x%0d=%08h", cycle, instr, wb_rd,
               wb_data, exp_rd, exp_data);
      end
    end
    $fclose(fd);
    $display("PASS R5 rv32_exec: %0d cycles, %0d writes, seed %0d", cycles, writes, seed);
    $finish;
  end
endmodule
