# Inside a RISC-V datapath

A processor sounds like a different world from a 4-bit counter. It is not. It has
registers, adders, muxes and a clock, and nothing else. This chapter looks at
reference design **R5**, a piece of a processor in about 120 lines of Verilog.

## What a processor does

A program is a list of **instructions** in memory, each one a number. A processor
repeats:

1. **Fetch** the next instruction from memory.
2. **Decode** it: which operation, on which registers?
3. **Execute** it: compute.
4. **Write back** the result to a register.

The set of instructions that it understands is its **instruction set architecture**,
or ISA. It is a contract between software and hardware. **RISC-V** is an ISA that is
free for anyone to use [[RV]](bibliography.md#rv). Its smallest 32-bit version is
RV32I.

Patterson and Hennessy [[PH]](bibliography.md#ph) develop a complete RISC-V
processor in chapter 4, and Harris and Harris [[HH]](bibliography.md#hh) do so in
chapter 7. They are the best next step after this chapter.

> **R5 is not a whole processor.** It does steps 2 to 4 for the arithmetic and logic
> instructions. It has no fetch, no memory access and no jumps.

## An instruction, bit by bit

RV32I has 32 registers, `x0` to `x31`, of 32 bits each. The instruction
`add x3, x1, x2` means x3 := x1 + x2. As a number:

```text
bits    31      25 24   20 19   15 14  12 11    7 6      0
field  |  funct7  |  rs2  |  rs1  |funct3|  rd   | opcode  |
value  | 0000000  | 00010 | 00001 | 000  | 00011 | 0110011 |
meaning             x2      x1     add     x3      register arithmetic

as a hexadecimal number:  0x002081B3
```

Decoding costs next to nothing, as the fields are at fixed places. Here is R5 after
import. The numbered lines, and the 32 registers themselves, are left out:

```text
{{#include listings/rv32-exec.txt}}
```

`rd = instr[11:7]` is only wiring: five wires out of the 32. The designers of RISC-V
kept `rs1`, `rs2` and `rd` in the same place in every format that has them, to make
exactly this cheap.

## The register file

```verilog
  assign regs[0] = '0;
  for (genvar i = 1; i < NREGS; i++) begin : g_reg
    always_ff @(posedge clk) begin
      if (rst) regs[i] <= '0;
      else if (we && rd == 5'(i)) regs[i] <= result;
    end
  end
```

(Slightly shortened.) The loop makes 31 registers of 32 bits. Each one compares `rd`
with its own number, to see whether it is meant. Each is our counter again: a
register, a reset, an enable and a mux.

`x0` is not a register at all. RISC-V says that it always reads as 0, so it is a
constant.

**Reading** means choosing one of 32 words: a tree of muxes, 32 bits wide. And R5
reads two registers at once, so there are two such trees. They are a large part of
the whole design.

## The ALU

The **arithmetic logic unit** does the computing. In Verilog it is one `case`
statement. After import:

```text
{{#include listings/rv32-alu.txt}}
```

Look at the middle. There is an adder, a subtractor, three shifters, two comparators
and three bitwise operations, **all working at once on the same inputs**. The chain
of muxes at the end picks one result. For `add`, the other results are computed and
thrown away. This is what "a circuit computes both branches" means on a larger scale.

You may notice waste: the adder and the subtractor could share most of their gates,
since a − b is a + ~b + 1. Textbook ALUs do just that. Here the designer wrote them
separately, and the tools take the text as it is. Finding such large-scale sharing
automatically is a hard and interesting problem, and pliron-circt does not do it yet.

## Follow one instruction

Let x1 = 5 and x2 = 7, and let `add x3, x1, x2` arrive with `instr_valid` = 1.

| Wire | Value | Why |
|---|---|---|
| `opcode` | `0110011` | register arithmetic |
| `rs1_val` | 5 | the first tree of muxes picks x1 |
| `rs2_val` | 7 | the second picks x2 |
| `alu_b` | 7 | a register instruction, so not the constant in the instruction |
| `alu_op` | `0000` | `alt` is 0 and `funct3` is 000: add |
| `alu_y` | 12 | the adder's result passes through the muxes |
| `we` | 1 | valid and supported, so write |

Then comes the clock edge. x3 becomes 12, and so does the output `wb_data`. All of
this takes one cycle.

It takes *one path*, too: decode, read, add, select, and on to the register. This
long path sets the clock speed. In the [table of sizes](arithmetic.md#what-it-costs-in-practice),
R5 has a depth of 150 nodes with small adders and 101 with fast ones.

Real processors cut the path into pieces, with registers in between. That is
**pipelining**: each instruction takes several cycles, but a new one can start in
every cycle, and the clock runs faster. It brings problems of its own, for example an
instruction that needs a result that is not written yet. Both textbooks explain how
to solve them.

## Through the whole flow

| Stage | R5 |
|---|---|
| State | 1030 register bits: 31 × 32 for the registers, 38 for the outputs |
| Strict AIG | 13,737 AND nodes with the smallest networks |
| Gate G1 | equal to Verilator in every cycle |
| Gate G2 | proved equal to the source, for every state and input |

The second to last line is a test. The last is a proof about a number of states with
more than 300 digits.

## Check yourself

<details>
<summary>What does <code>add x0, x1, x2</code> do?</summary>

Nothing that you can see in the registers. The sum is computed, but no register has
the number 0, so it is not stored. (R5 still shows it at `wb_data`.)

</details>

<details>
<summary>Which bit of the instruction distinguishes <code>sub</code> from <code>add</code>?</summary>

Bit 30, which R5 calls `alt`. It also distinguishes the arithmetic right shift from
the logical one.

</details>

**Read more:** [[PH]](bibliography.md#ph) chapter 4; [[HH]](bibliography.md#hh)
chapters 6 and 7; [[RV]](bibliography.md#rv) for the instructions themselves.
