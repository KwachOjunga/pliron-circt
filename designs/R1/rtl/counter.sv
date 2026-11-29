// R1: counter with synchronous, active-high reset and an enable.
//
// At every rising edge of clk:
//   if rst:      count := 0          (reset has priority over enable)
//   else if en:  count := count + 1  (wraps modulo 2^WIDTH)
//   else:        count := count
module counter #(
    parameter int WIDTH = 8
) (
    input  logic             clk,
    input  logic             rst,
    input  logic             en,
    output logic [WIDTH-1:0] count
);
  always_ff @(posedge clk) begin
    if (rst) begin
      count <= '0;
    end else if (en) begin
      count <= count + WIDTH'(1);
    end
  end
endmodule
