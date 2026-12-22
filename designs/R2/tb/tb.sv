// R2 testbench: random operations against an integer reference model.
module tb;
  localparam int WIDTH = 16;
  localparam int CYCLES = 20000;
  localparam longint unsigned MASK = (64'd1 << WIDTH) - 1;

  logic clk;
  logic [3:0] op;
  logic [WIDTH-1:0] a, b, result;

  alu #(.WIDTH(WIDTH)) dut (.clk, .op, .a, .b, .result);

  initial begin
    clk = 1'b0;
    forever #5 clk = ~clk;
  end

  // Sign-extend a WIDTH-bit value into a 64-bit signed integer.
  function automatic longint sext(longint unsigned v);
    return (v & (64'd1 << (WIDTH - 1))) != 0 ? longint'(v | ~MASK) : longint'(v);
  endfunction

  function automatic longint unsigned model(int o, longint unsigned x, longint unsigned y);
    int sh = int'(y % 64'(WIDTH));
    case (o)
      0: return (x + y) & MASK;
      1: return (x - y) & MASK;
      2: return x & y;
      3: return x | y;
      4: return x ^ y;
      5: return (x << sh) & MASK;
      6: return x >> sh;
      7: return longint'(sext(x) >>> sh) & MASK;
      8: return sext(x) < sext(y) ? 1 : 0;
      9: return x < y ? 1 : 0;
      10: return x == y ? 1 : 0;
      default: return 0;
    endcase
  endfunction

  // Mostly random operands, with edge values a quarter of the time.
  function automatic logic [WIDTH-1:0] operand();
    case ($urandom_range(7))
      0: return '0;
      1: return '1;
      2: return {1'b1, {(WIDTH - 1) {1'b0}}};
      3: return {1'b0, {(WIDTH - 1) {1'b1}}};
      default: return WIDTH'($urandom);
    endcase
  endfunction

  int unsigned seed;
  int cycles;
  string trace_path;
  int fd;
  longint unsigned expected;

  initial begin
    if (!$value$plusargs("seed=%d", seed)) seed = 1;
    if (!$value$plusargs("trace=%s", trace_path)) trace_path = "trace.txt";
    if (!$value$plusargs("cycles=%d", cycles)) cycles = CYCLES;
    void'($urandom(seed));
    fd = $fopen(trace_path, "w");
    if (fd == 0) $fatal(1, "cannot open trace file %s", trace_path);

    for (int cycle = 0; cycle < cycles; cycle++) begin
      @(negedge clk);
      op = 4'($urandom_range(15));
      a  = operand();
      b  = operand();
      expected = model(int'(op), longint'(a), longint'(b));
      @(posedge clk);
      #1;
      $fdisplay(fd, "%0d op=%0h a=%0h b=%0h result=%0h", cycle, op, a, b, result);
      if (longint'(result) != expected) begin
        $fatal(1, "cycle %0d: op=%0d a=%0h b=%0h result=%0h, expected %0h", cycle, op, a, b,
               result, expected);
      end
    end
    $fclose(fd);
    $display("PASS R2 alu: %0d cycles, seed %0d", cycles, seed);
    $finish;
  end
endmodule
