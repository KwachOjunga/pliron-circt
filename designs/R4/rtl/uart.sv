// R4: UART with independent transmitter and receiver sharing one clock.
//
// The two halves are not connected inside the design. The testbench loops tx
// back to rx. Both use the same CLKS_PER_BIT, and rst_n is asynchronous and
// active low.
module uart #(
    parameter int CLKS_PER_BIT = 8
) (
    input  logic       clk,
    input  logic       rst_n,
    input  logic       tx_start,
    input  logic [7:0] tx_data,
    output logic       tx,
    output logic       tx_busy,
    input  logic       rx,
    output logic       rx_valid,
    output logic [7:0] rx_data,
    output logic       rx_frame_error
);
  uart_tx #(
      .CLKS_PER_BIT(CLKS_PER_BIT)
  ) u_tx (
      .clk,
      .rst_n,
      .start(tx_start),
      .data (tx_data),
      .tx,
      .busy (tx_busy)
  );

  uart_rx #(
      .CLKS_PER_BIT(CLKS_PER_BIT)
  ) u_rx (
      .clk,
      .rst_n,
      .rx,
      .valid(rx_valid),
      .data(rx_data),
      .frame_error(rx_frame_error)
  );
endmodule
