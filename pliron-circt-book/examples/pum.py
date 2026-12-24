#!/usr/bin/env python3
"""Turns an and-inverter graph into a program for a DRAM that computes.

This belongs to the chapter "Processing in DRAM and pliron-circt". It is a small
model for the book, and not a part of the compiler.

    pum.py                      check the model and the programs in the book
    pum.py in.aig [out.aig]     compile a file that pliron-circt has written;
                                out.aig gets the function of the *program*,
                                for an equivalence checker to compare
"""

import sys
from itertools import combinations, product

# ---------------------------------------------------------------- the machine
# The six compute rows of an Ambit subarray, and the 16 addresses that open them
# (Seshadri and Mutlu, "In-DRAM Bulk Bitwise Execution Engine", table 2).
# "~" is the side of a dual-contact cell that is wired to the inverted bit line.
ADDRESSES = [
    "T0", "T1", "T2", "T3", "DCC0", "~DCC0", "DCC1", "~DCC1",
    "~DCC0 T0", "~DCC1 T1", "T2 T3", "T0 T3",
    "T0 T1 T2", "T1 T2 T3", "DCC0 T1 T2", "DCC1 T0 T3",
]  # fmt: skip
B = {f"B{i}": a.split() for i, a in enumerate(ADDRESSES)}
TRIPLES = ("B12", "B13", "B14", "B15")


def other_side(cell):
    return cell[1:] if cell[0] == "~" else "~" + cell


def run(program, rows, maj, inv):
    """Executes the commands. `rows` maps a row to its content; `maj` and `inv` say
    how to compute, so the same machine runs on bits, on words and on formulas."""

    def read(cell):
        return inv(rows[cell[1:]]) if cell[0] == "~" else rows[cell]

    def write(cell, value):
        rows[cell.lstrip("~")] = inv(value) if cell[0] == "~" else value

    for source, target in program:  # AAP source, target
        cells = B.get(source, [source])
        assert len(cells) in (1, 3), "two open rows have no majority"
        # The source stays open while the target opens. A dual-contact cell that is open
        # on both sides would join the two bit lines.
        assert not any(other_side(c) in B.get(target, [target]) for c in cells)
        value = read(cells[0]) if len(cells) == 1 else maj(*map(read, cells))
        for cell in cells:  # opening a row also writes it
            write(cell, value)
        for cell in B.get(target, [target]):
            assert cell not in ("C0", "C1"), "the constant rows are never written"
            write(cell, value)
    return rows


def on_words(mask):
    """Majority and NOT for integers whose bits are separate columns."""
    return (lambda a, b, c: a & b | c & (a | b)), (lambda a: a ^ mask)


# ------------------------------------------------------------- majority graphs
# A literal is 2 * node + inverted, as in AIGER. Node 0 is the constant 0.
def small_functions():
    """For functions of three inputs: the fewest majorities (up to 3) that make them.
    An entry is the list of steps; each step is three literals over [0, x, y, z,
    step 1, step 2, ...]."""
    base = [0x00, 0xAA, 0xCC, 0xF0]
    best = {}
    level = [((), tuple(base))]
    for i, t in enumerate(base):
        best.setdefault(t, ((), 2 * i))
        best.setdefault(t ^ 255, ((), 2 * i + 1))
    for _ in range(3):
        grown = {}
        for steps, values in level:
            for picks in combinations(range(len(values)), 3):
                # maj(~a, ~b, ~c) = ~maj(a, b, c), so one inversion is enough
                for flip in (None, 0, 1, 2):
                    a, b, c = (values[p] ^ (255 if k == flip else 0) for k, p in enumerate(picks))
                    t = a & b | c & (a | b)
                    if t in values or t ^ 255 in values:
                        continue
                    step = tuple(2 * p + (k == flip) for k, p in enumerate(picks))
                    key = frozenset((*values, t))
                    if key not in grown:
                        grown[key] = ((*steps, step), (*values, t))
                    node = 2 * len(values)
                    best.setdefault(t, ((*steps, step), node))
                    best.setdefault(t ^ 255, ((*steps, step), node + 1))
        level = list(grown.values())
    return best


def cut_function(aig, node, leaves):
    """The truth table of `node` over its cut."""
    value = {0: 0, **dict(zip(leaves, (0xAA, 0xCC, 0xF0)))}

    def walk(n):
        if n not in value:
            a, b = aig["ands"][n]
            value[n] = (walk(a >> 1) ^ 255 * (a & 1)) & (walk(b >> 1) ^ 255 * (b & 1))
        return value[n]

    return walk(node)


def to_majority(aig, library, recover=True):
    """Covers the AIG with cuts of up to three leaves, and returns a list of majority
    nodes and the output literals.

    The first choice is by area flow: a node that is used twice counts half for each
    user. That is only an estimate. So afterwards each choice is tried again, and what
    counts is the size of the whole result (`recover`)."""
    fanout = {}
    for lit in [l for pair in aig["ands"].values() for l in pair] + aig["outputs"]:
        fanout[lit >> 1] = fanout.get(lit >> 1, 0) + 1
    cuts, flow, options = {0: [()]}, {0: 0.0}, {}
    for n in aig["inputs"]:
        cuts[n], flow[n] = [(n,)], 0.0
    for n, (a, b) in aig["ands"].items():
        found = {tuple(sorted({*p, *q})) for p in cuts[a >> 1] for q in cuts[b >> 1]}
        ranked, unmatched = [], []
        for cut in (c for c in found if len(c) <= 3):
            table = cut_function(aig, n, cut)
            if table in library:
                cost = len(library[table][0]) + sum(flow[x] for x in cut)
                ranked.append((cost, len(cut), cut, table))
            else:  # no use here, but a node above may need it
                unmatched.append(cut)
        options[n] = sorted(ranked)[:12]
        flow[n] = options[n][0][0] / max(1, fanout.get(n, 1))
        cuts[n] = [o[2] for o in options[n]] + sorted(unmatched)[:4] + [(n,)]
    choice = {n: 0 for n in options}
    best = cover(aig, library, options, choice)
    for _ in range(3 if recover else 0):
        before = len(best[0])
        for n in options:
            for k in range(len(options[n])):
                old, choice[n] = choice[n], k
                new = cover(aig, library, options, choice)
                if len(new[0]) < len(best[0]):
                    best = new
                else:
                    choice[n] = old
        if len(best[0]) == before:
            break
    return best


def cover(aig, library, options, choice):
    """The majorities for the chosen cuts, starting from the outputs. Equal ones are
    shared, also between cuts."""
    first = 1 + len(aig["inputs"])
    gates, shared = [], {}
    literal = {0: 0, **{n: 2 * (i + 1) for i, n in enumerate(aig["inputs"])}}

    def build(n):
        if n not in literal:
            _, _, cut, table = options[n][choice[n]]
            steps, out = library[table]
            local = [0, *(build(x) for x in cut)] + [0] * (3 - len(cut))
            for step in steps:
                flip, key = normal([local[l >> 1] ^ (l & 1) for l in step])
                if key not in shared:
                    gates.append(key)
                    shared[key] = 2 * (first + len(gates) - 1)
                local.append(shared[key] ^ flip)
            literal[n] = local[out >> 1] ^ (out & 1)
        return literal[n]

    return gates, [build(lit >> 1) ^ (lit & 1) for lit in aig["outputs"]]


def normal(lits):
    """The same majority with at most one inverted operand: (output inverted, operands)."""
    flip = sum(l & 1 for l in lits) >= 2
    return int(flip), tuple(sorted(l ^ flip for l in lits))


# --------------------------------------------------------------- the commands
def to_commands(inputs, gates, outputs):
    """Orders are kept; for each majority the cheapest of the four triples is chosen,
    given what the last ones have left in the compute rows."""
    first = 1 + inputs
    # A constant 1 is a row of its own, so inverting it costs nothing.
    home = {0: "C0", 1: "C1", **{2 * i: f"D{i}" for i in range(1, first)}}
    holds = {}  # compute row -> literal
    program = []

    def aap(source, target):
        program.append((source, target))

    def address(cell):
        return next(k for k, v in B.items() if v == [cell])

    for g, operands in enumerate(gates):
        best = None
        for triple in TRIPLES:
            for order in ((0, 1, 2), (0, 2, 1), (1, 0, 2), (1, 2, 0), (2, 0, 1), (2, 1, 0)):
                loads = []
                for cell, k in zip(B[triple], order):
                    lit = operands[k]
                    if holds.get(cell) == lit:
                        continue
                    if lit in home:
                        loads.append((home[lit], address(cell)))
                    elif cell.startswith("DCC"):
                        loads.append((home[lit ^ 1], address("~" + cell)))
                    else:  # an inverted value in a plain row has to go through a DCC
                        spare = "DCC1" if triple != "B15" else "DCC0"
                        loads += [(home[lit ^ 1], address("~" + spare)), (address(spare), address(cell))]
                if best is None or len(loads) < len(best[1]):
                    best = triple, loads
        triple, loads = best
        for source, target in loads:
            aap(source, target)
            for cell in B[target]:
                lit = next((l for l, r in home.items() if r == source), None)
                if lit is None:  # copied out of a dual-contact cell
                    lit = holds[B[source][0]]
                holds[cell.lstrip("~")] = lit ^ (cell[0] == "~")
        node = first + g
        home[2 * node] = f"D{node}"
        aap(triple, home[2 * node])
        for cell in B[triple]:
            holds[cell] = 2 * node
    for i, lit in enumerate(outputs):
        if lit in home:
            aap(home[lit], f"OUT{i}")
        else:
            aap(home[lit ^ 1], "B5")
            aap("B4", f"OUT{i}")
            holds.pop("DCC0", None)
    return shorten(program, len(outputs))


def shorten(program, outputs):
    """A result that is only copied to an output goes there directly."""
    program = list(program)
    for i in range(outputs):
        at = next(k for k, (_, t) in enumerate(program) if t == f"OUT{i}")
        source = program[at][0]
        reads = [k for k, (s, _) in enumerate(program) if s == source]
        writes = [k for k, (_, t) in enumerate(program) if t == source]
        if source not in B and len(reads) == 1 and len(writes) == 1:
            program[writes[0]] = (program[writes[0]][0], f"OUT{i}")
            del program[at]
    return program


def compile_aig(aig, library):
    # Trying every choice takes too long for large graphs
    gates, outputs = to_majority(aig, library, recover=len(aig["ands"]) <= 300)
    return gates, to_commands(len(aig["inputs"]), gates, outputs)


def rows_needed(program, inputs):
    """The most data rows that hold a live intermediate result at one time."""
    last = {s: k for k, (s, _) in enumerate(program)}
    live = most = 0
    ends = {}
    for k, (_, t) in enumerate(program):
        live -= ends.pop(k, 0)
        if t[0] == "D" and int(t[1:]) > inputs and t in last:
            live += 1
            ends[last[t]] = ends.get(last[t], 0) + 1
        most = max(most, live)
    return most


# ---------------------------------------------------------------------- AIGER
def read_aiger(data):
    header, _, rest = data.partition(b"\n")
    magic, _, i, l, o, a = header.split()[:6]
    assert magic == b"aig" and l == b"0", "a binary file without latches is needed"
    i, o, a = int(i), int(o), int(a)
    outputs = []
    for _ in range(o):
        line, _, rest = rest.partition(b"\n")
        outputs.append(int(line))
    at, ands = 0, {}

    def number():
        nonlocal at
        value = shift = 0
        while True:
            byte = rest[at]
            at += 1
            value |= (byte & 127) << shift
            shift += 7
            if byte < 128:
                return value

    for n in range(i + 1, i + 1 + a):
        x = 2 * n - number()
        ands[n] = (x, x - number())
    return {"inputs": list(range(1, i + 1)), "ands": ands, "outputs": outputs, "names": rest[at:]}


def write_aiger(inputs, ands, outputs, names):
    def number(n):
        out = bytearray()
        while n >= 128:
            out.append(n & 127 | 128)
            n >>= 7
        return bytes(out) + bytes([n])

    body = b"".join(
        number(2 * (inputs + 1 + k) - x) + number(x - y) for k, (x, y) in enumerate(ands)
    )
    head = f"aig {inputs + len(ands)} {inputs} 0 {len(outputs)} {len(ands)}\n"
    return head.encode() + "".join(f"{l}\n" for l in outputs).encode() + body + names


def program_as_aig(program, aig):
    """Runs the program on formulas: every row holds a literal of a new AIG. It is built
    from the commands alone, and knows nothing of the graph that they came from."""
    inputs, ands, known = len(aig["inputs"]), [], {}

    def conj(x, y):
        x, y = max(x, y), min(x, y)
        if y == 0 or x ^ 1 == y:
            return 0
        if y == 1 or x == y:
            return x
        if (x, y) not in known:
            ands.append((x, y))
            known[x, y] = 2 * (inputs + len(ands))
        return known[x, y]

    def maj(a, b, c):
        either = conj(a ^ 1, b ^ 1) ^ 1
        return conj(conj(a, b) ^ 1, conj(c, either) ^ 1) ^ 1

    rows = {"C0": 0, "C1": 1, **{f"D{i}": 2 * i for i in range(1, inputs + 1)}}
    run(program, rows, maj, lambda x: x ^ 1)
    outputs = [rows[f"OUT{i}"] for i in range(len(aig["outputs"]))]
    return write_aiger(inputs, ands, outputs, aig["names"])


# --------------------------------------------------------------------- checks
def evaluate(aig, words, mask):
    value = {0: 0, **dict(zip(aig["inputs"], words))}
    lit = lambda l: value[l >> 1] ^ (mask if l & 1 else 0)
    for n, (a, b) in aig["ands"].items():
        value[n] = lit(a) & lit(b)
    return [lit(l) for l in aig["outputs"]]


def simulate(aig, program, count=4096):
    """Compares program and graph in many columns: all inputs if they fit, else random."""
    import random

    n = len(aig["inputs"])
    everything = 2**n <= 65536
    count = 2**n if everything else count
    mask = (1 << count) - 1
    rng = random.Random(1)
    if everything:
        words = [sum(1 << k for k in range(count) if k >> i & 1) for i in range(n)]
    else:
        words = [rng.getrandbits(count) for _ in range(n)]
    rows = {"C0": 0, "C1": mask, **{f"D{i + 1}": w for i, w in enumerate(words)}}
    run(program, rows, *on_words(mask))
    assert [rows[f"OUT{i}"] for i in range(len(aig["outputs"]))] == evaluate(aig, words, mask)
    return "all inputs" if everything else f"{count} random inputs"


# The shortest program that a search over all orders of commands has found for one bit of
# an addition, if every value that is moved is an operand, a constant, or a majority that
# the sum needs. "carry" is a data row: the old carry before, and the new one after.
FULL_ADDER = """
    a B4       b B12      carry B10   B14 carry
    B1 B5      a B9       B15 B2      B14 sum
"""


def bit_serial(slice_, width):
    """Repeats a program for one bit, with the rows of the next bit each time."""
    step = [tuple(slice_.split()[k : k + 2]) for k in range(0, len(slice_.split()), 2)]
    program = [("C0", "carry")]
    for i in range(width):
        name = {"a": f"a{i}", "b": f"b{i}", "sum": f"sum{i}"}
        program += [(name.get(s, s), name.get(t, t)) for s, t in step]
    return program


def check_adder(width):
    """Every pair of numbers at once: each has its own column."""
    pairs = list(product(range(2**width), repeat=2))
    mask = (1 << len(pairs)) - 1
    column = lambda values, i: sum(1 << k for k, v in enumerate(values) if v >> i & 1)
    rows = {"C0": 0, "C1": mask}
    for i in range(width):
        rows[f"a{i}"] = column([a for a, _ in pairs], i)
        rows[f"b{i}"] = column([b for _, b in pairs], i)
    program = bit_serial(FULL_ADDER, width)
    run(program, rows, *on_words(mask))
    for i in range(width):
        assert rows[f"sum{i}"] == column([a + b for a, b in pairs], i)
        assert rows[f"b{i}"] == column([b for _, b in pairs], i), "the operands survive"
    assert rows["carry"] == column([a + b for a, b in pairs], width)
    return len(program)


def margin(inputs, opened, cell=10, line=80, supply=1.1):
    """The least that the bit line moves, in mV, for a majority of `inputs` with `opened`
    rows. Rows that are left over hold half the supply. Capacitances in fF."""
    copies = opened // inputs
    return 1000 * supply / 2 * copies * cell / (line + opened * cell)


def main(args):
    library = small_functions()
    if args:
        with open(args[0], "rb") as f:
            aig = read_aiger(f.read())
        gates, program = compile_aig(aig, library)
        how = simulate(aig, program)
        size = f"{len(aig['ands'])} ANDs -> {len(gates)} majorities -> {len(program)} commands"
        print(f"{size}, {rows_needed(program, len(aig['inputs']))} spare rows; simulated: {how}")
        if len(program) <= 40:
            print("\n".join(f"  AAP {s}, {t}" for s, t in program))
        if len(args) > 1:
            with open(args[1], "wb") as f:
                f.write(program_as_aig(program, aig))
        return
    print("functions of three inputs made by at most three majorities:", len(library))
    print("commands to add 6-bit numbers, all pairs checked:", check_adder(6))
    print("the least movement of the bit line, in mV:")
    for inputs, opened in ((3, 3), (3, 4), (3, 32), (5, 32), (7, 32), (9, 32)):
        print(f"  majority of {inputs}, {opened:2} rows open: {margin(inputs, opened):5.0f}")


if __name__ == "__main__":
    main(sys.argv[1:])
