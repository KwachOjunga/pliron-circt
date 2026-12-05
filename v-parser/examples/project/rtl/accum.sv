// Saturating accumulator with an asynchronous, active-low reset.
module accumulator #(
    parameter int W = 16
) (
    input  logic         clk,
    input  logic         rst_n,
    input  logic         valid,
    input  logic [W-1:0] sample,
    output logic [W-1:0] total,
    output logic         saturated
);
  logic [W-1:0] sum;
  logic         ovf;

  sat_add #(.W(W)) u_add (
      .a(total),
      .b(sample),
      .y(sum),
      .ovf
  );

  always_ff @(posedge clk or negedge rst_n) begin
    if (!rst_n) begin
      total     <= '0;
      saturated <= 1'b0;
    end else if (valid) begin
      total     <= sum;
      saturated <= saturated | ovf;
    end
  end
endmodule
