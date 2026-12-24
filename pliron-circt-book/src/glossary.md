# Glossary

| Term | Meaning |
|---|---|
| **2DEG** | Two-dimensional electron gas: a very thin, highly conducting layer of electrons at a boundary |
| **AAP** | Activate, activate, precharge: the DRAM command sequence that copies a row, or the majority of three rows, to another row |
| **Activity** | The fraction of cycles in which a node switches |
| **AIG** | And-inverter graph: a circuit drawn with only two-input ANDs and inversions |
| **AIGER** | A file format for AIGs |
| **ALU** | Arithmetic logic unit, the part of a processor that computes |
| **AQFP** | Adiabatic quantum flux parametron: superconducting logic whose natural gate is majority |
| **Asynchronous reset** | A reset that acts at once, without waiting for the clock |
| **Attribute** | A constant fact attached to an operation, such as a reset's polarity |
| **Band gap** | The range of energies that no electron in a crystal can have |
| **Bank** | A part of a DRAM chip that can open and close its rows independently of the others |
| **Bit line** | The wire that all cells of a column share. It carries what is read or written |
| **Black box** | A module whose inside is unknown to the compiler |
| **Canonical form** | The one agreed way to write something, so that equal things look equal |
| **Cell** | See *standard cell* |
| **Channel** | The wires between a memory controller and its modules |
| **Chiplet** | A small chip made to be joined with others in one package |
| **Clock** | The signal whose rising edges tell all the registers when to act |
| **CMOS** | Logic from pairs of n-channel and p-channel transistors, which uses almost no power at rest |
| **Combinational** | Without memory: the outputs depend only on the present inputs |
| **Corner** | A combination of temperature, voltage and manufacturing variation |
| **Critical field** | The electric field at which a material breaks down |
| **Critical path** | The slowest path, which limits the clock speed |
| **Crossbar** | A grid of wires with a memory cell at each crossing |
| **Cut** | A set of signals that together determine a node. The basis of mapping to LUTs |
| **DCFL** | Direct-coupled FET logic: gates from n-channel transistors only, with a load that always conducts |
| **Depth** | The number of gates on the longest path |
| **Dialect** | A family of IR operations and types for one level of detail |
| **Doping** | Adding a few foreign atoms to a semiconductor to supply electrons or holes |
| **DRAM** | Dynamic RAM: a bit is the charge in a small capacitor, which leaks and must be refreshed |
| **DRC** | Design rule check: can the factory make these shapes? |
| **Dual-contact cell** | A DRAM cell that can be connected to the bit line or to its inverse, used for NOT |
| **ECC** | Error-correcting code: extra bits with which wrong bits can be found and repaired |
| **Elaboration** | Turning a description with parameters into concrete hardware |
| **Epitaxy** | Growing one crystal on another, which guides the order of the atoms |
| **Figure of merit** | One number that ranks materials for one particular job |
| **FinFET** | A transistor whose channel is an upright fin, with the gate on three sides |
| **Flip-flop** | A memory for one bit, updated at the clock edge |
| **FPGA** | Field-programmable gate array: a chip whose circuit is loaded from a file |
| **Full adder** | A circuit that adds three bits, giving a sum and a carry |
| **Gate** | A small circuit for one logic function. Also: a checkpoint of the flow (G1 to G4) |
| **GDSII** | The file format for the finished drawing of a chip |
| **HEMT** | High electron mobility transistor: its channel is a 2DEG |
| **Heterojunction** | A boundary between two different semiconductors |
| **High-level synthesis** | Making RTL from a program, by choosing the cycles and units |
| **Hold time** | How long data must stay still after the clock edge |
| **Hole** | A missing electron in a full band. It acts as a positive carrier |
| **Instance** | One use of a module |
| **IR** | Intermediate representation: the compiler's own form of the design |
| **ISA** | Instruction set architecture: the instructions that a processor understands |
| **Josephson junction** | Two superconductors with a thin barrier. The switch of superconducting logic |
| **Latch** | A memory without a clock edge, usually created by accident |
| **Latency** | The number of cycles until a result arrives |
| **Lattice mismatch** | The difference in atomic spacing between two crystals grown on each other |
| **Leakage** | Current that flows through a transistor that is off |
| **Liberty** | The file format that describes a cell library |
| **Logic in memory** | Computing with the memory cells themselves, without moving the data out |
| **Logical effort** | How much worse than an inverter a gate is at driving a load |
| **Lowering** | Rewriting a design at a lower, more detailed level |
| **LUT** | Look-up table: a small memory that acts as any function of its inputs |
| **LVS** | Layout versus schematic: do the shapes form the circuit in the netlist? |
| **Majority** | A gate whose output is what at least two of its three inputs say |
| **Mapping** | Choosing library cells for the logic |
| **Memory controller** | The logic that turns requests into DRAM commands, and chooses their order |
| **Memristor** | A device whose resistance depends on its past |
| **MIG** | Majority-inverter graph |
| **Miter** | Two circuits joined so that one output says whether they differ |
| **Mobility** | How fast a carrier drifts, for each unit of electric field |
| **Mux** | Multiplexer: passes on one of its inputs, chosen by a select signal |
| **Netlist** | A list of cells and their connections |
| **Operation** | One step or part in the IR, with operands and results |
| **Pass** | A step of the compiler that goes over the whole design |
| **Path balancing** | Giving all paths to a gate the same number of clocked stages |
| **PDK** | Process design kit: a factory's rules and models |
| **PIM** | Processing in memory: both PuM and PnM |
| **Pipeline** | Logic cut into stages with registers in between |
| **PnM** | Processing near memory: ordinary logic beside the memory cells |
| **Polarization** | The built-in charge separation in a crystal such as gallium nitride |
| **Precharge** | Bringing the bit lines to their resting voltage before a read |
| **PuM** | Processing using memory: the cells themselves compute |
| **Rank** | The DRAM chips that act together to give the full width of a channel |
| **Refinement** | Making a design more precise without contradicting it |
| **Refresh** | Reading and rewriting DRAM rows in time, before their charge has leaked away |
| **Register** | A group of flip-flops that hold one word |
| **Retention time** | How long a DRAM cell keeps its bit without refresh |
| **Row buffer** | The sense amplifiers of a bank, while they hold an open row |
| **Row conflict** | A request to a bank in which another row is open |
| **RowHammer** | The loss of bits in rows next to one that is opened very often |
| **RowPress** | The loss of bits in rows next to one that is kept open for long |
| **RSFQ** | Rapid single flux quantum: superconducting logic with pulses |
| **RTL** | Register-transfer level: describing hardware as registers and the logic between them |
| **SAT** | The question whether a logic formula can be true for some input |
| **Sense amplifier** | The circuit at the end of a bit line that turns a small change into a full 0 or 1 |
| **Setup time** | How long before the clock edge the data must be ready |
| **Signless** | Of a word: neither signed nor unsigned until an operation reads it |
| **Skew** | The difference in when the clock edge arrives at two registers |
| **SRAM** | Static RAM: a bit is held by two inverters in a ring |
| **SSA** | Static single assignment: each value is defined in exactly one place |
| **Standard cell** | A ready-made piece of layout for a gate or a flip-flop |
| **State** | Everything that a design remembers from one cycle to the next |
| **Strict AIG** | In this project: single bits only, and at most two inputs for each node |
| **Subarray** | A block of some 500 to 1000 DRAM rows that share their sense amplifiers |
| **Substrate** | The material on which something is built: a wafer, or the floor of a package |
| **Subthreshold swing** | The gate voltage needed to change the off current tenfold. At least 60 mV at room temperature |
| **Synchronous** | Acting only at the clock edge |
| **Systolic array** | A grid of simple units in which data flow from neighbour to neighbour |
| **Threshold voltage** | The gate voltage at which a transistor begins to conduct |
| **Tunnelling** | The passing of an electron through a barrier that it could not climb |
| **Two's complement** | The usual way to write negative numbers, where the top bit counts as negative |
| **Verifier** | Code that checks that an operation is well formed |
| **Wide-bandgap** | Of a semiconductor: with a gap much larger than silicon's |
| **Word line** | The wire that connects all cells of a row to their bit lines |
| **XAG** | XOR-AND graph: like an AIG, but with XOR nodes as well |
| **Yield** | The share of the chips that work |
