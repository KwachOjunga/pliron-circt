// R4 testbench: send random bytes with tx looped back to rx, and check that
// every byte arrives once, in order, without a framing error. Also checks the
// tx line against an independent model of the frame.
module tb;
  localparam int CLKS_PER_BIT = 8;
  localparam int BYTES = 400;

  logic clk;
  logic rst_n, tx_start, tx, tx_busy, rx_valid, rx_frame_error;
  logic [7:0] tx_data, rx_data;

  uart #(.CLKS_PER_BIT(CLKS_PER_BIT)) dut (.*, .rx(tx));

  initial begin
    clk = 1'b0;
    forever #5 clk = ~clk;
  end

  int unsigned seed;
  int cycles;
  int n;
  string trace_path;
  int fd;
  int cycle;
  logic [7:0] sent[$];
  int received;

  // Trace every cycle; check every received byte.
  initial forever begin
    @(posedge clk);
    #1;
    $fdisplay(fd, "%0d rst_n=%0h tx_start=%0h tx_data=%0h tx=%0h tx_busy=%0h rx_valid=%0h rx_data=%0h rx_frame_error=%0h",
              cycle, rst_n, tx_start, tx_data, tx, tx_busy, rx_valid, rx_data, rx_frame_error);
    cycle++;
    if (rx_valid) begin
      if (rx_frame_error) $fatal(1, "cycle %0d: framing error", cycle);
      if (sent.size() == 0) $fatal(1, "cycle %0d: received %0h, nothing was sent", cycle, rx_data);
      if (rx_data !== sent[0]) $fatal(1, "cycle %0d: received %0h, expected %0h", cycle, rx_data,
                                      sent[0]);
      void'(sent.pop_front());
      received++;
    end
  end

  // The tx line must match the 8N1 frame for each byte. Called at the first
  // negedge after the edge that accepted tx_start, when the start bit is
  // already on the line: each bit is checked for CLKS_PER_BIT negedges.
  task automatic check_frame(logic [7:0] byte_);
    logic [9:0] frame = {1'b1, byte_, 1'b0};
    for (int b = 0; b < 10; b++) begin
      for (int c = 0; c < CLKS_PER_BIT; c++) begin
        if (tx !== frame[b]) $fatal(1, "cycle %0d: tx bit %0d is %0b, expected %0b", cycle, b, tx,
                                    frame[b]);
        @(negedge clk);
      end
    end
  endtask

  initial begin
    if (!$value$plusargs("seed=%d", seed)) seed = 1;
    if (!$value$plusargs("trace=%s", trace_path)) trace_path = "trace.txt";
    // Send BYTES bytes, and go on until at least `cycles` cycles have run.
    if (!$value$plusargs("cycles=%d", cycles)) cycles = 0;
    void'($urandom(seed));
    fd = $fopen(trace_path, "w");
    if (fd == 0) $fatal(1, "cannot open trace file %s", trace_path);

    cycle = 0;
    received = 0;
    tx_start = 1'b0;
    tx_data = '0;
    rst_n = 1'b0;
    repeat (3) @(negedge clk);
    rst_n = 1'b1;

    for (n = 0; n < BYTES || cycle < cycles; n++) begin
      // Random idle gap between frames.
      repeat ($urandom_range(4)) @(negedge clk);
      tx_data  = 8'($urandom);
      tx_start = 1'b1;
      sent.push_back(tx_data);
      @(negedge clk);
      tx_start = 1'b0;
      check_frame(sent[$]);
      while (tx_busy) @(negedge clk);
    end
    // Let the receiver finish the last frame.
    repeat (4 * CLKS_PER_BIT) @(negedge clk);
    if (received != n) $fatal(1, "received %0d bytes, expected %0d", received, n);
    $fclose(fd);
    $display("PASS R4 uart: %0d bytes, %0d cycles, seed %0d", n, cycle, seed);
    $finish;
  end
endmodule
