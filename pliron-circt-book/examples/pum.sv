// Operations for the chapter "Processing in DRAM and pliron-circt".

// One bit of an addition: what a bit-serial program repeats for every bit.
module full_adder (
    input  logic a, b, c,
    output logic sum, carry
);
  assign sum   = a ^ b ^ c;
  assign carry = (a & b) | (c & (a | b));
endmodule

module add8 (
    input  logic [7:0] a, b,
    output logic [7:0] y
);
  assign y = a + b;
endmodule

module greater8 (
    input  logic [7:0] a, b,
    output logic y
);
  assign y = a > b;
endmodule

module equal8 (
    input  logic [7:0] a, b,
    output logic y
);
  assign y = a == b;
endmodule

module max8 (
    input  logic [7:0] a, b,
    output logic [7:0] y
);
  assign y = a > b ? a : b;
endmodule

module bitcount8 (
    input  logic [7:0] a,
    output logic [3:0] y
);
  // Written out, as pliron-circt does not read loops in processes yet
  assign y = 4'(a[0]) + 4'(a[1]) + 4'(a[2]) + 4'(a[3])
           + 4'(a[4]) + 4'(a[5]) + 4'(a[6]) + 4'(a[7]);
endmodule

module mul8 (
    input  logic [7:0] a, b,
    output logic [7:0] y
);
  assign y = a * b;
endmodule
