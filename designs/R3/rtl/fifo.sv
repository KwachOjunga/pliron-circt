// R3: synchronous FIFO, DEPTH entries of WIDTH bits, flop memory.
//
// Everything is sampled at the rising edge of clk, using the state before the
// edge:
//   - push is accepted only if the FIFO is not full;
//   - pop is accepted only if the FIFO is not empty;
//   - an accepted pop sets rdata to the oldest entry and rvalid to 1, and
//     rvalid is 0 on every cycle without an accepted pop.
// push and pop may both be accepted in one cycle. A read and a write never
// touch the same entry in one cycle: the pointers are equal only when the FIFO
// is empty (no pop) or full (no push). The memory is read-first by
// construction, and needs no read-during-write policy.
//
// rst is synchronous and active high. It empties the FIFO and clears rvalid.
// The memory contents are not reset.
module fifo #(
    parameter int WIDTH = 8,
    parameter int DEPTH = 16
) (
    input  logic             clk,
    input  logic             rst,
    input  logic             push,
    input  logic [WIDTH-1:0] wdata,
    input  logic             pop,
    output logic [WIDTH-1:0] rdata,
    output logic             rvalid,
    output logic             full,
    output logic             empty
);
  localparam int A = $clog2(DEPTH);

  logic [WIDTH-1:0] mem[DEPTH];
  logic [A-1:0] wr_ptr, rd_ptr;
  logic [A:0] count;
  logic do_push, do_pop;

  assign full = count == (A + 1)'(DEPTH);
  assign empty = count == '0;
  assign do_push = push && !full;
  assign do_pop = pop && !empty;

  always_ff @(posedge clk) begin
    if (do_push) begin
      mem[wr_ptr] <= wdata;
    end
  end

  always_ff @(posedge clk) begin
    if (rst) begin
      wr_ptr <= '0;
      rd_ptr <= '0;
      count  <= '0;
      rvalid <= 1'b0;
    end else begin
      rvalid <= do_pop;
      if (do_push) wr_ptr <= wr_ptr + A'(1);
      if (do_pop) begin
        rd_ptr <= rd_ptr + A'(1);
        rdata  <= mem[rd_ptr];
      end
      case ({do_push, do_pop})
        2'b10:   count <= count + (A + 1)'(1);
        2'b01:   count <= count - (A + 1)'(1);
        default: count <= count;
      endcase
    end
  end
endmodule
