# Glossary

| Term | Meaning |
|---|---|
| **AIG** | And-inverter graph: a circuit drawn with only two-input ANDs and inversions |
| **AIGER** | A file format for AIGs |
| **ALU** | Arithmetic logic unit, the part of a processor that computes |
| **Asynchronous reset** | A reset that acts at once, without waiting for the clock |
| **Attribute** | A constant fact attached to an operation, such as a reset's polarity |
| **Black box** | A module whose inside is unknown to the compiler |
| **Canonical form** | The one agreed way to write something, so that equal things look equal |
| **Cell** | See *standard cell* |
| **Clock** | The signal whose rising edges tell all the registers when to act |
| **Combinational** | Without memory: the outputs depend only on the present inputs |
| **Corner** | A combination of temperature, voltage and manufacturing variation |
| **Critical path** | The slowest path, which limits the clock speed |
| **Depth** | The number of gates on the longest path |
| **Dialect** | A family of IR operations and types for one level of detail |
| **DRC** | Design rule check: can the factory make these shapes? |
| **Elaboration** | Turning a description with parameters into concrete hardware |
| **Flip-flop** | A memory for one bit, updated at the clock edge |
| **Full adder** | A circuit that adds three bits, giving a sum and a carry |
| **Gate** | A small circuit for one logic function. Also: a checkpoint of the flow (G1 to G4) |
| **GDSII** | The file format for the finished drawing of a chip |
| **Hold time** | How long data must stay still after the clock edge |
| **Instance** | One use of a module |
| **IR** | Intermediate representation: the compiler's own form of the design |
| **ISA** | Instruction set architecture: the instructions that a processor understands |
| **Latch** | A memory without a clock edge, usually created by accident |
| **Latency** | The number of cycles until a result arrives |
| **Liberty** | The file format that describes a cell library |
| **Lowering** | Rewriting a design at a lower, more detailed level |
| **LVS** | Layout versus schematic: do the shapes form the circuit in the netlist? |
| **Mapping** | Choosing library cells for the logic |
| **Miter** | Two circuits joined so that one output says whether they differ |
| **Mux** | Multiplexer: passes on one of its inputs, chosen by a select signal |
| **Netlist** | A list of cells and their connections |
| **Operation** | One step or part in the IR, with operands and results |
| **Pass** | A step of the compiler that goes over the whole design |
| **PDK** | Process design kit: a factory's rules and models |
| **Pipeline** | Logic cut into stages with registers in between |
| **Refinement** | Making a design more precise without contradicting it |
| **Register** | A group of flip-flops that hold one word |
| **RTL** | Register-transfer level: describing hardware as registers and the logic between them |
| **SAT** | The question whether a logic formula can be true for some input |
| **Setup time** | How long before the clock edge the data must be ready |
| **Signless** | Of a word: neither signed nor unsigned until an operation reads it |
| **Skew** | The difference in when the clock edge arrives at two registers |
| **SSA** | Static single assignment: each value is defined in exactly one place |
| **Standard cell** | A ready-made piece of layout for a gate or a flip-flop |
| **State** | Everything that a design remembers from one cycle to the next |
| **Strict AIG** | In this project: single bits only, and at most two inputs for each node |
| **Synchronous** | Acting only at the clock edge |
| **Two's complement** | The usual way to write negative numbers, where the top bit counts as negative |
| **Verifier** | Code that checks that an operation is well formed |
