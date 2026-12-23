// Techmap for gate G2: an asynchronous reset as a synchronous one, which is how
// `synth::module_to_aig` exports it. The gate compares the kind of each reset
// separately.
module \$adff (CLK, ARST, D, Q);
  parameter WIDTH = 1;
  parameter CLK_POLARITY = 1'b1;
  parameter ARST_POLARITY = 1'b1;
  parameter ARST_VALUE = 0;
  input CLK, ARST;
  input [WIDTH-1:0] D;
  output [WIDTH-1:0] Q;
  \$sdff #(
      .WIDTH(WIDTH),
      .CLK_POLARITY(CLK_POLARITY),
      .SRST_POLARITY(ARST_POLARITY),
      .SRST_VALUE(ARST_VALUE)
  ) _TECHMAP_REPLACE_ (.CLK(CLK), .SRST(ARST), .D(D), .Q(Q));
endmodule
