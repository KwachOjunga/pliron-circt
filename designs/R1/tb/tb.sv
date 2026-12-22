// R1 testbench: random rst/en against a reference model of the counter.
module tb;
  localparam int WIDTH = 8;
  localparam int CYCLES = 10000;

  logic clk;
  logic rst, en;
  logic [WIDTH-1:0] count;

  counter #(.WIDTH(WIDTH)) dut (.clk, .rst, .en, .count);

  initial begin
    clk = 1'b0;
    forever #5 clk = ~clk;
  end

  int unsigned seed;
  int cycles;
  string trace_path;
  int fd;
  int unsigned model;

  initial begin
    if (!$value$plusargs("seed=%d", seed)) seed = 1;
    if (!$value$plusargs("trace=%s", trace_path)) trace_path = "trace.txt";
    if (!$value$plusargs("cycles=%d", cycles)) cycles = CYCLES;
    void'($urandom(seed));
    fd = $fopen(trace_path, "w");
    if (fd == 0) $fatal(1, "cannot open trace file %s", trace_path);

    model = 0;
    for (int cycle = 0; cycle < cycles; cycle++) begin
      @(negedge clk);
      // Reset is asserted for the first cycle, then about 1 in 32 cycles.
      rst = (cycle == 0) || ($urandom_range(31) == 0);
      en  = 1'($urandom_range(1));
      @(posedge clk);
      if (rst) model = 0;
      else if (en) model = (model + 1) % (1 << WIDTH);
      #1;
      $fdisplay(fd, "%0d rst=%0h en=%0h count=%0h", cycle, rst, en, count);
      if (32'(count) != model) begin
        $fatal(1, "cycle %0d: count=%0h, expected %0h", cycle, count, model);
      end
    end
    $fclose(fd);
    $display("PASS R1 counter: %0d cycles, seed %0d", cycles, seed);
    $finish;
  end
endmodule
