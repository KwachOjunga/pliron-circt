#!/usr/bin/env python3
"""Works out the numbers of the chapters on memory: the read of a DRAM cell, its
leak, the cost of refresh, the time of an access, and RowHammer counted in
electrons. Needs only Python. Run it, change an input, and run it again.

    python3 memory.py             print the numbers
    python3 memory.py figures     also draw the two computed figures again

The inputs are rounded values for a DDR4 chip. They are typical, and belong to
no particular product. What follows from them is an estimate of the same kind."""

import sys
from math import erfc, exp, sqrt
from pathlib import Path

Q = 1.602e-19  # C, the charge of an electron

# The cell and its bit line
VDD = 1.1  # V
C_CELL, C_LINE = 10e-15, 80e-15  # F
MARGIN = 25e-3  # V, the smallest change of the bit line that is read safely

# Times, in seconds (DDR4-3200)
T_RCD, T_CL, T_RP, T_RAS = 13.75e-9, 13.75e-9, 13.75e-9, 32e-9
T_RC = T_RAS + T_RP
T_BURST = 2.5e-9  # 8 transfers of 64 bits
T_FAW = 21e-9  # no more than 4 rows may be opened within this time
WINDOW, REF_PER_WINDOW, T_RFC = 64e-3, 8192, 350e-9  # refresh, for a chip of 8 Gb

# Openings of neighbouring rows until the first bit flips
KIM14, KIM20 = 139_000, 9_600


def show(what, value, unit=""):
    print(f"  {what:<60}{value:>12.4g} {unit}")


def swing(cell_volt, c_line=C_LINE):
    """Change of a bit line that rests at half the supply, when a cell joins it."""
    return (cell_volt - VDD / 2) * C_CELL / (C_CELL + c_line)


FULL = C_CELL * VDD / Q  # electrons between empty and full
LOWEST = VDD / 2 + MARGIN * (C_CELL + C_LINE) / C_CELL  # lowest voltage still read as 1
BUDGET = C_CELL * (VDD - LOWEST) / Q  # electrons that may leak in


def shape():
    print("The shape of an array")
    rho, eps = 1.7e-8, 3.0 * 8.854e-12
    width, height, pitch = 20e-9, 40e-9, 50e-9

    def delay(cells):
        length = cells * pitch
        r = rho * length / (width * height)
        return 0.38 * r * 2 * eps * length * (height / width + 1)

    show("wires for 2^20 cells in one row", 2**20 + 1)
    show("... in a square of 1024 by 1024", 2048)
    show("delay of the bare wire past 2^20 cells", delay(2**20) * 1e6, "us")
    show("... past 1024 cells", delay(1024) * 1e12, "ps")


def spread():
    print("Spread: how many cells of 80 million lie beyond n sigma, one side")
    for n in (3, 4, 5, 6):
        show(f"{n} sigma", 80e6 * erfc(n / sqrt(2)) / 2)


def cell():
    print("One DRAM cell")
    show("electrons between empty and full", FULL)
    show("change of the bit line, full cell", swing(VDD) * 1e3, "mV")
    for c in (40e-15, 160e-15, 320e-15):
        show(f"... with a bit line of {c * 1e15:.0f} fF", swing(VDD, c) * 1e3, "mV")
    show("lowest cell voltage that still reads as 1", LOWEST, "V")
    show("electrons that may leak in before that", BUDGET)
    show("... as a part of the full charge", BUDGET / FULL)


def refresh():
    print("Leak and refresh")
    show("leak of a cell that just lasts 64 ms", BUDGET / WINDOW, "electrons/s")
    show("... as a current", BUDGET / WINDOW * Q * 1e15, "fA")
    show("... time between two electrons", WINDOW / BUDGET * 1e6, "us")
    show("a cell that lasts 10 s", BUDGET / 10, "electrons/s")
    show("time between two refresh commands", WINDOW / REF_PER_WINDOW * 1e6, "us")
    show("part of the time spent on refresh", 100 * T_RFC * REF_PER_WINDOW / WINDOW, "%")


def access():
    print("One access of 64 bytes")
    for name, t in (("row hit", T_CL), ("bank closed", T_RCD + T_CL), ("row conflict", T_RP + T_RCD + T_CL)):
        show(name, (t + T_BURST) * 1e9, "ns")
    show("a conflict in cycles of 4 GHz", (T_RP + T_RCD + T_CL + T_BURST) * 4e9)
    show("rate, always the open row", 64 / T_BURST / 1e9, "GB/s")
    show("rate, a new row of the same bank each time", 64 / T_RC / 1e9, "GB/s")
    show("rate, new rows in many banks", 64 * 4 / T_FAW / 1e9, "GB/s")


def hammer():
    print("RowHammer, in electrons")
    most = WINDOW / T_RC
    show("openings of rows in one bank in 64 ms, at most", most)
    show("... leaving time for refresh", most * (1 - T_RFC * REF_PER_WINDOW / WINDOW))
    for name, n in (("2014", KIM14), ("2020", KIM20)):
        show(f"{name}: openings until the first flip", n)
        show("... time that takes", n * T_RC * 1e3, "ms")
        show("... electrons for each opening", BUDGET / n)
        show("... refresh would take this part of the time", 100 * T_RFC * REF_PER_WINDOW / (n * T_RC), "%")
    # A neighbour's word line rises by 3 V, and 5% of it reaches the victim's gate.
    bump, slope = 0.05 * 3.0, 0.09
    factor = 10 ** (bump / slope)
    show("a gate lifted by 150 mV leaks more by a factor of", factor)
    for name, hold in (("a cell that just lasts 64 ms", WINDOW), ("a cell that lasts 10 s", 10.0)):
        show(f"... electrons for each opening, {name}", BUDGET / hold * factor * T_RAS)
    for p in (0.001, 0.0072):
        for n in (KIM14, KIM20):
            show(f"PARA, p = {p}: chance of no rescue in {n} openings", (1 - p / 2) ** n)


HEAD = ('<svg viewBox="0 0 640 {h}" xmlns="http://www.w3.org/2000/svg" role="img" aria-label="{label}" '
        'font-family="sans-serif" font-size="14" fill="currentColor" stroke="none">\n')


def path(points, extra=""):
    d = "M" + "L".join(f"{x:.1f} {y:.1f}" for x, y in points)
    return f'  <path d="{d}" fill="none" stroke="currentColor" stroke-width="1.8" {extra}/>\n'


def text(x, y, s, extra=""):
    return f'  <text x="{x}" y="{y}" {extra}>{s}</text>\n'


def draw_read():
    """Bit line and cell during a read: exponentials towards the values above."""
    x = lambda t: 70 + t * 10.4
    y = lambda v: 230 - v / VDD * 190
    share, sense, close, end = 5.0, 9.0, 32.0, 46.0  # ns
    mid, met = VDD / 2, VDD / 2 + swing(VDD)

    def line(t):
        if t < share: return mid
        if t < sense: return mid + (met - mid) * (1 - exp(-(t - share) / 0.8))
        if t < close: return VDD - (VDD - met) * exp(-(t - sense) / 3.0)
        return mid + (VDD - mid) * exp(-(t - close) / 2.5)

    def store(t):
        if t < share: return VDD
        if t < sense: return met + (VDD - met) * exp(-(t - share) / 0.6)
        if t < close: return VDD - (VDD - met) * exp(-(t - sense) / 4.5)
        return store(close - 1e-9)

    ts = [i / 5 for i in range(0, int(end * 5) + 1)]
    out = HEAD.format(h=290, label="Voltage of a DRAM cell and its bit line during one read. The cell drops almost to half "
                      "the supply, the bit line rises by 61 millivolts, then both are driven to the full supply")
    for t in (share, sense, close):
        out += f'  <path d="M{x(t):.1f} 30V236" stroke="currentColor" stroke-width="0.7" stroke-dasharray="3 3" opacity="0.6"/>\n'
    out += '  <path d="M70 30V236H560" fill="none" stroke="currentColor" stroke-width="1.2"/>\n'
    out += path([(x(t), y(line(t))) for t in ts]) + path([(x(t), y(store(t))) for t in ts], 'stroke-dasharray="7 4"')
    out += text(62, 45, "1.1 V", 'text-anchor="end"') + text(62, 140, "0.55 V", 'text-anchor="end"') + text(62, 235, "0", 'text-anchor="end"')
    out += text(80, 160, "bit line") + text(78, 32, "cell")
    for a, b, s in ((0, share, "rest"), (share, sense, "share"), (sense, close, "amplify and restore"), (close, end, "close")):
        out += text(f"{x((a + b) / 2):.0f}", 256, s, 'text-anchor="middle" font-size="12"')
    out += text(315, 280, "time: one row cycle, about 46 ns", 'text-anchor="middle" font-size="12"')
    return out + "</svg>\n"


def draw_hammer():
    """Voltage of a victim: at rest, and hammered at the rates of 2014 and 2020."""
    x = lambda ms: 80 + ms * 7.2
    y = lambda v: 40 + (VDD - v) / (VDD - 0.55) * 200
    out = HEAD.format(h=310, label="Voltage of a DRAM cell between two refreshes. At rest it stays above the limit for "
                      "64 milliseconds. Hammered, it falls below the limit after 6 milliseconds in a chip of 2014, and after 0.4 milliseconds in one of 2020")
    out += '  <path d="M80 30V240H560" fill="none" stroke="currentColor" stroke-width="1.2"/>\n'
    out += f'  <path d="M80 {y(LOWEST):.1f}H541" stroke="currentColor" stroke-width="1" stroke-dasharray="6 4"/>\n'
    out += f'  <path d="M{x(64):.1f} 30V240" stroke="currentColor" stroke-width="0.7" stroke-dasharray="3 3"/>\n'
    drop = VDD - LOWEST
    out += path([(x(0), y(VDD)), (x(64), y(VDD - drop * 0.35))])
    for n in (KIM14, KIM20):
        ms = n * T_RC * 1e3
        stop = (VDD - 0.55) / drop * ms
        out += path([(x(0), y(VDD)), (x(stop), y(0.55))])
    out += text(72, 45, "1.1 V", 'text-anchor="end"') + text(72, f"{y(LOWEST) + 5:.0f}", f"{LOWEST:.2f} V", 'text-anchor="end"') + text(72, 244, "0.55 V", 'text-anchor="end"')
    out += text(330, 58, "a leaky cell, left in peace")
    out += text(300, f"{y(LOWEST) - 8:.0f}", "below this line a 1 is read as a 0", 'font-size="12"')
    out += text(170, 215, "hammered, chip of 2014: 6 ms") + text(110, 24, "hammered, chip of 2020: 0.4 ms")
    out += '  <path d="M106 20L84 60" stroke="currentColor" stroke-width="0.8"/>\n'
    out += text(f"{x(0):.0f}", 262, "refresh", 'text-anchor="middle" font-size="12"') + text(f"{x(64):.0f}", 262, "next refresh, 64 ms", 'text-anchor="middle" font-size="12"')
    out += text(315, 290, "time", 'text-anchor="middle" font-size="12"')
    return out + "</svg>\n"


if __name__ == "__main__":
    for part in (shape, spread, cell, refresh, access, hammer):
        part()
    if "figures" in sys.argv[1:]:
        where = Path(__file__).resolve().parent.parent / "src/figures"
        (where / "dram-read.svg").write_text(draw_read(), encoding="utf-8")
        (where / "hammer.svg").write_text(draw_hammer(), encoding="utf-8")
