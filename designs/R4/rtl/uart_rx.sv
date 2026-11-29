// UART receiver: 8N1 frames, CLKS_PER_BIT clock cycles per bit.
//
// rx passes through a two-flop synchronizer. A falling edge starts a frame;
// the start bit is checked at its middle, then each data bit and the stop bit
// are sampled CLKS_PER_BIT cycles apart. When the stop bit has been sampled,
// valid is 1 for one cycle with the received byte on data, and frame_error is
// 1 in the same cycle if the stop bit was 0. A start bit that is no longer 0
// at its middle is treated as a glitch and ignored. rst_n is asynchronous and
// active low.
module uart_rx #(
    parameter int CLKS_PER_BIT = 8
) (
    input  logic       clk,
    input  logic       rst_n,
    input  logic       rx,
    output logic       valid,
    output logic [7:0] data,
    output logic       frame_error
);
  localparam int CW = $clog2(CLKS_PER_BIT);

  typedef enum logic [1:0] {
    IDLE,
    START,
    DATA,
    STOP
  } state_t;

  state_t state;
  logic [1:0] sync;
  logic rx_s;
  logic [CW-1:0] clks;
  logic [2:0] bit_idx;

  assign rx_s = sync[1];

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      sync <= 2'b11;
      state <= IDLE;
      clks <= '0;
      bit_idx <= '0;
      data <= '0;
      valid <= 1'b0;
      frame_error <= 1'b0;
    end else begin
      sync <= {sync[0], rx};
      valid <= 1'b0;
      frame_error <= 1'b0;
      unique case (state)
        IDLE: begin
          clks <= '0;
          if (!rx_s) state <= START;
        end
        START:
        if (clks == CW'(CLKS_PER_BIT / 2 - 1)) begin
          clks <= '0;
          bit_idx <= '0;
          state <= rx_s ? IDLE : DATA;
        end else begin
          clks <= clks + CW'(1);
        end
        DATA:
        if (clks == CW'(CLKS_PER_BIT - 1)) begin
          clks <= '0;
          data[bit_idx] <= rx_s;
          if (bit_idx == 3'd7) state <= STOP;
          else bit_idx <= bit_idx + 3'd1;
        end else begin
          clks <= clks + CW'(1);
        end
        STOP:
        if (clks == CW'(CLKS_PER_BIT - 1)) begin
          clks <= '0;
          valid <= 1'b1;
          frame_error <= !rx_s;
          state <= IDLE;
        end else begin
          clks <= clks + CW'(1);
        end
      endcase
    end
  end
endmodule
