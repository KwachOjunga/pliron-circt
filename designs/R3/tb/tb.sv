// R3 testbench: random push/pop against a queue model of the FIFO.
module tb;
  localparam int WIDTH = 8;
  localparam int DEPTH = 16;
  localparam int CYCLES = 20000;

  logic clk;
  logic rst, push, pop, rvalid, full, empty;
  logic [WIDTH-1:0] wdata, rdata;

  fifo #(.WIDTH(WIDTH), .DEPTH(DEPTH)) dut (.*);

  initial begin
    clk = 1'b0;
    forever #5 clk = ~clk;
  end

  int unsigned seed;
  int cycles;
  string trace_path;
  int fd;
  logic [WIDTH-1:0] model[$];
  logic exp_rvalid;
  logic [WIDTH-1:0] exp_rdata;
  int pops;
  int push_bias;

  initial begin
    if (!$value$plusargs("seed=%d", seed)) seed = 1;
    if (!$value$plusargs("trace=%s", trace_path)) trace_path = "trace.txt";
    if (!$value$plusargs("cycles=%d", cycles)) cycles = CYCLES;
    void'($urandom(seed));
    fd = $fopen(trace_path, "w");
    if (fd == 0) $fatal(1, "cannot open trace file %s", trace_path);

    pops = 0;
    for (int cycle = 0; cycle < cycles; cycle++) begin
      @(negedge clk);
      // Drift between mostly-pushing and mostly-popping phases, so the FIFO
      // spends time both full and empty.
      push_bias = ((cycle / 200) % 2 == 0) ? 3 : 1;
      rst   = (cycle == 0) || ($urandom_range(999) == 0);
      push  = $urandom_range(3) < push_bias;
      pop   = $urandom_range(3) >= push_bias;
      wdata = WIDTH'($urandom);

      // Reference model, on the state before the edge.
      exp_rvalid = 1'b0;
      if (rst) begin
        model.delete();
      end else begin
        if (pop && model.size() > 0) begin
          exp_rvalid = 1'b1;
          exp_rdata  = model.pop_front();
          pops++;
        end
        // The DUT checks `full` before the pop, so compare against the
        // size before this cycle's pop.
        if (push && (model.size() + (exp_rvalid ? 1 : 0)) < DEPTH) model.push_back(wdata);
      end

      @(posedge clk);
      #1;
      $fdisplay(fd, "%0d rst=%0h push=%0h wdata=%0h pop=%0h rdata=%0h rvalid=%0h full=%0h empty=%0h",
                cycle, rst, push, wdata, pop, rdata, rvalid, full, empty);
      if (rvalid !== exp_rvalid) $fatal(1, "cycle %0d: rvalid=%0b, expected %0b", cycle, rvalid,
                                        exp_rvalid);
      if (exp_rvalid && rdata !== exp_rdata) begin
        $fatal(1, "cycle %0d: rdata=%0h, expected %0h", cycle, rdata, exp_rdata);
      end
      if (full !== (model.size() == DEPTH)) $fatal(1, "cycle %0d: full=%0b, model size %0d", cycle,
                                                   full, model.size());
      if (empty !== (model.size() == 0)) $fatal(1, "cycle %0d: empty=%0b, model size %0d", cycle,
                                                empty, model.size());
    end
    $fclose(fd);
    $display("PASS R3 fifo: %0d cycles, %0d pops, seed %0d", cycles, pops, seed);
    $finish;
  end
endmodule
