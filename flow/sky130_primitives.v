// The primitives (UDPs) of sky130_fd_sc_hd that its models of flops and muxes use,
// as modules, for gate G3. Yosys does not read `primitive`.
//
// Each follows the table of its namesake in primitives.v, for inputs that are 0 or
// 1. A mistake here can make the gate fail, and cannot hide a wrong netlist unless
// it happens to undo the error: the source does not use these.
//
// Latches, scan cells and flops with both a set and a reset are not here. A netlist
// that has one is an error in the gate.

module \sky130_fd_sc_hd__udp_dff$P (output reg Q, input D, input CLK);
  always @(posedge CLK) Q <= D;
endmodule

module \sky130_fd_sc_hd__udp_dff$PR (output reg Q, input D, input CLK, input RESET);
  always @(posedge CLK or posedge RESET)
    if (RESET) Q <= 1'b0;
    else Q <= D;
endmodule

module \sky130_fd_sc_hd__udp_dff$PS (output reg Q, input D, input CLK, input SET);
  always @(posedge CLK or posedge SET)
    if (SET) Q <= 1'b1;
    else Q <= D;
endmodule

module sky130_fd_sc_hd__udp_mux_2to1 (output X, input A0, input A1, input S);
  assign X = S ? A1 : A0;
endmodule

module sky130_fd_sc_hd__udp_mux_2to1_N (output Y, input A0, input A1, input S);
  assign Y = ~(S ? A1 : A0);
endmodule

module sky130_fd_sc_hd__udp_mux_4to2 (
    output X, input A0, input A1, input A2, input A3, input S0, input S1
);
  assign X = S1 ? (S0 ? A3 : A2) : (S0 ? A1 : A0);
endmodule
