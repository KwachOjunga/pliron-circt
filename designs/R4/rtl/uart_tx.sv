// UART transmitter: 8N1 frames, CLKS_PER_BIT clock cycles per bit.
//
// When idle (busy = 0) and start = 1 at a rising edge, data is captured and a
// frame is sent on tx: one start bit (0), eight data bits LSB first, and one
// stop bit (1). busy is 1 from the edge after start until the stop bit ends.
// tx is 1 when idle. rst_n is asynchronous and active low.
module uart_tx #(
    parameter int CLKS_PER_BIT = 8
) (
    input  logic       clk,
    input  logic       rst_n,
    input  logic       start,
    input  logic [7:0] data,
    output logic       tx,
    output logic       busy
);
  localparam int CW = $clog2(CLKS_PER_BIT);

  typedef enum logic [1:0] {
    IDLE,
    START,
    DATA,
    STOP
  } state_t;

  state_t state;
  logic [CW-1:0] clks;
  logic [2:0] bit_idx;
  logic [7:0] shift;
  logic bit_done;

  assign bit_done = clks == CW'(CLKS_PER_BIT - 1);
  assign busy = state != IDLE;

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      state <= IDLE;
      clks <= '0;
      bit_idx <= '0;
      shift <= '0;
      tx <= 1'b1;
    end else begin
      clks <= (state == IDLE || bit_done) ? '0 : clks + CW'(1);
      unique case (state)
        IDLE: begin
          tx <= 1'b1;
          if (start) begin
            shift <= data;
            state <= START;
            tx <= 1'b0;
          end
        end
        START:
        if (bit_done) begin
          state <= DATA;
          bit_idx <= '0;
          tx <= shift[0];
        end
        DATA:
        if (bit_done) begin
          if (bit_idx == 3'd7) begin
            state <= STOP;
            tx <= 1'b1;
          end else begin
            bit_idx <= bit_idx + 3'd1;
            tx <= shift[bit_idx+3'd1];
          end
        end
        STOP: if (bit_done) state <= IDLE;
      endcase
    end
  end
endmodule
