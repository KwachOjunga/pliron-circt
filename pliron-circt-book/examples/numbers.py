#!/usr/bin/env python3
"""Works out the numbers that the chapters on electronics, materials and
hardware derive. Needs only Python. Run it, change an input, and run it again.

The material data are rounded textbook values for pure crystals at 300 K."""

from itertools import product
from math import exp, log, pi, sqrt

q, k, h, m0 = 1.602e-19, 1.381e-23, 6.626e-34, 9.109e-31  # C, J/K, J s, kg
eps0 = 8.854e-14  # F/cm
T = 300.0
kT = k * T / q  # in eV


def show(what, value, unit=""):
    print(f"  {what:<58}{value:>12.4g} {unit}")


# name: gap eV, permittivity, electron mobility cm2/Vs, critical field MV/cm,
#       saturation velocity 1e7 cm/s
MATERIALS = {
    "Si": (1.12, 11.7, 1400, 0.3, 1.0),
    "Ge": (0.66, 16.2, 3900, 0.1, 0.6),
    "GaAs": (1.42, 12.9, 8500, 0.4, 1.2),
    "4H-SiC": (3.26, 9.7, 950, 2.5, 2.0),
    "GaN": (3.4, 8.9, 1200, 3.3, 2.5),
    "Ga2O3": (4.8, 10.0, 200, 8.0, 2.0),
    "diamond": (5.5, 5.7, 3800, 10.0, 1.5),
    "AlN": (6.1, 8.5, 300, 12.0, 1.7),
}


def electricity():
    print("Electricity")
    show("electrons per second in 1 uA", 1e-6 / q)
    show("energy to charge 1 fF to 0.7 V, C V^2", 1e-15 * 0.7**2 * 1e15, "fJ")
    show("power of 1e9 nodes, 1 fF, 0.7 V, 3 GHz, 10% active", 1e9 * 1e-15 * 0.49 * 3e9 * 0.1, "W")
    rho, eps_ox = 1.7e-8, 3.0 * 8.854e-12
    for w, t, name in ((1e-6, 1e-6, "1 um thick wire"), (20e-9, 40e-9, "20 x 40 nm wire")):
        for length in (1e-4, 1e-3):
            r = rho * length / (w * t)
            c = 2 * eps_ox * length * (t / w + 1)  # neighbours one width away
            show(f"0.38 R C, {name}, {length*1e6:.0f} um", 0.38 * r * c * 1e12, "ps")
    show("Landauer limit k T ln 2", k * T * log(2), "J")
    show("... and C V^2 above is larger by", 1e-15 * 0.49 / (k * T * log(2)), "times")


def bands():
    print("Bands and carriers")
    show("k T / q", kT * 1e3, "mV")
    show("best subthreshold swing, ln(10) k T / q", log(10) * kT * 1e3, "mV/decade")
    show("... at 77 K", log(10) * k * 77 / q * 1e3, "mV/decade")
    for name, gap, nc, nv in (("Ge", 0.66, 1.0e19, 5e18), ("Si", 1.12, 2.8e19, 1.8e19),
                              ("GaAs", 1.42, 4.7e17, 9e18), ("GaN", 3.4, 2.3e18, 4.6e19)):
        show(f"intrinsic carriers, {name}", sqrt(nc * nv) * exp(-gap / 2 / kT), "per cm3")
        t = 500.0 + 273
        show(f"... at 500 C", sqrt(nc * nv) * (t / T) ** 1.5 * exp(-gap / 2 / (k * t / q)), "per cm3")
    show("mean time between collisions, Si (m* = 0.26)", 1400e-4 * 0.26 * m0 / q * 1e12, "ps")
    show("resistivity of Si with 1e17 donors, mobility 700", 1 / (q * 1e17 * 700), "ohm cm")
    show("resistivity of pure Si", 1 / (q * 1e10 * (1400 + 450)), "ohm cm")
    show("binding energy of a donor in Si, 13.6 m*/eps^2", 13.6e3 * 0.26 / 11.7**2, "meV")
    for name, gap in (("Si", 1.12), ("GaAs", 1.42), ("GaN", 3.4), ("In0.15Ga0.85N, about", 2.75)):
        show(f"wavelength of the gap, {name}", 1239.8 / gap, "nm")


def junctions():
    print("Junctions and transistors")
    na = nd = 1e17
    vbi = kT * log(na * nd / 1e20)
    w = sqrt(2 * 11.7 * eps0 * vbi / q * (1 / na + 1 / nd))
    show("built-in voltage, Si, 1e17 on both sides", vbi, "V")
    show("width of the depletion region", w * 1e7, "nm")
    show("... and its peak field", 2 * vbi / w / 1e6, "MV/cm")
    show("leakage factor of 0.1 V lower threshold", 10 ** (0.1 / (log(10) * kT)))
    show("tunnelling through 1 nm more SiO2 (3.1 eV, 0.5 m0), falls by",
         exp(2 * 1e-9 * sqrt(2 * 0.5 * m0 * 3.1 * q) / (h / 2 / pi)))
    show("dopants in a 20 x 20 x 10 nm channel at 1e18", 1e18 * 4e-18)


def merit():
    print("Figures of merit, relative to silicon")
    si = MATERIALS["Si"]
    print(f"  {'':10}{'Baliga':>10}{'Johnson':>10}{'R at 1 kV':>16}{'drift at 1 kV':>16}")
    for name, (_, eps, mu, ec, v) in MATERIALS.items():
        baliga = eps * mu * ec**3 / (si[1] * si[2] * si[3] ** 3)
        johnson = (ec * v / (si[3] * si[4])) ** 2
        r = 4 * 1000**2 / (eps * eps0 * mu * (ec * 1e6) ** 3) * 1e3
        width = 2 * 1000 / (ec * 1e6) * 1e4
        print(f"  {name:10}{baliga:>10.4g}{johnson:>10.4g}{r:>10.3g} mOcm2{width:>13.3g} um")


def gan():
    print("The electron gas of Al0.25Ga0.75N on GaN (constants of Ambacher and others)")
    x, d = 0.25, 20e-7
    spontaneous = 0.052 * x
    a0, a = 3.189, 3.189 - 0.077 * x
    e31, e33 = -0.11 * x - 0.49, 0.73 * x + 0.73
    c13, c33 = 5 * x + 103, -32 * x + 405
    piezo = -2 * (a0 - a) / a * (e31 - e33 * c13 / c33)
    sigma = (spontaneous + piezo) * 1e-4 / q
    gap = 6.13 * x + 3.42 * (1 - x) - x * (1 - x)
    phi, dec, eps = 1.3 * x + 0.84, 0.7 * (gap - 3.42), -0.5 * x + 9.5
    ns = sigma
    for _ in range(200):  # the Fermi level depends on ns: repeat until it settles
        hbar, m = h / 2 / pi, 0.22 * m0
        e0 = (9 * pi * hbar * q**2 / (8 * eps0 * 100 * sqrt(8 * m)) * ns * 1e4 / eps) ** (2 / 3) / q
        ef = e0 + pi * hbar**2 * ns * 1e4 / m / q
        ns = 0.5 * ns + 0.5 * (sigma - eps * eps0 / (d * q) * (phi + ef - dec))
    show("charge by spontaneous polarization", spontaneous * 1e-4 / q, "per cm2")
    show("charge by strain (piezoelectric)", piezo * 1e-4 / q, "per cm2")
    show("total fixed charge", sigma, "per cm2")
    show("electrons in the gas under a 20 nm barrier", ns, "per cm2")
    show("sheet resistance at mobility 2000", 1 / (q * ns * 2000), "ohm/square")
    show("field of that fixed charge in GaN", sigma * q / (8.9 * eps0) / 1e6, "MV/cm")
    si111 = 5.431 / sqrt(2)
    for name, s in (("silicon (111)", si111), ("sapphire", 4.758 / sqrt(3)), ("SiC", 3.081), ("AlN", 3.112)):
        show(f"lattice of GaN compared with {name}", (3.189 / s - 1) * 100, "%")
    show("shrinks more than silicon from 1050 C to 25 C by", (5.59 - 2.6) * 1e-6 * 1025 * 100, "%")
    show("AlGaN is stretched by", (a0 - a) / a * 100, "%")


def beyond():
    print("Superconductors and light")
    phi0 = h / 2 / q
    show("flux quantum", phi0, "V s")
    show("energy of one pulse at 0.1 mA", 1e-4 * phi0, "J")
    show("1 mV pulse with that area lasts", phi0 / 1e-3 * 1e12, "ps")
    show("energy to remove 1 W at 4.2 K, Carnot", (300 - 4.2) / 4.2, "W")
    show("light in silicon (index 3.5), 1550 nm becomes", 1550 / 3.5, "nm")
    show("phase shift pi with index change 1e-4 needs", 1.55e-6 / 2 / 1e-4 * 1e3, "mm")


def machines():
    print("Machines and memory")
    show("DRAM read: 0.55 V x 10 fF shared with 80 fF", 0.55 * 10 / 90 * 1e3, "mV")
    for ones in range(4):
        v = (10 * 1.1 * ones + 80 * 0.55) / (30 + 80)
        show(f"DRAM, 3 cells at once, {ones} ones, bit line moves by", (v - 0.55) * 1e3, "mV")
    show("one HBM4 stack, 2048 bits at 8 Gb/s", 2048 * 8 / 8 / 1000, "TB/s")
    n = 256
    show("256 x 256 array, words read per edge per cycle", 2 * n)
    show("... and multiplications per cycle", n * n)


def logic():
    """Checks the Boolean claims by trying every input."""
    print("Logic, checked for every input")
    maj = lambda a, b, c: int(a + b + c >= 2)
    nor = lambda *v: int(not any(v))
    imp = lambda p, r: int(not p or r)
    for a, b in product((0, 1), repeat=2):
        assert maj(a, b, 0) == (a & b) and maj(a, b, 1) == (a | b)
        n1 = nor(a, b)
        assert nor(nor(nor(a, n1), nor(b, n1)), 0) == a ^ b  # 5 NORs
        assert imp(b, imp(a, 0)) == 1 - (a & b)  # NAND by implication
    for a, b, c in product((0, 1), repeat=3):
        carry = maj(a, b, c)
        assert carry == int(a + b + c > 1)
        assert maj(1 - carry, maj(a, b, 1 - c), c) == a ^ b ^ c  # sum: 3 majorities in all
        assert carry == ((a ^ b) & (a ^ c)) ^ a  # one AND, the rest XOR
    print("  all hold")


def in_memory():
    """Runs the algorithms of the chapter on logic in memory."""
    print("Logic in memory, checked for every input")
    nor = lambda *v: int(not any(v))
    maj = lambda a, b, c: int(a + b + c >= 2)
    for a, b, c in product((0, 1), repeat=3):
        n1 = nor(a, b)  # MAGIC: a full adder in nine NORs
        n4 = nor(nor(a, n1), nor(b, n1))
        n5 = nor(n4, c)
        assert nor(nor(n4, n5), nor(c, n5)) == a ^ b ^ c and nor(n1, n5) == int(a + b + c > 1)
    for p_, q_, r in product((0, 1), repeat=3):  # PLiM: R := maj(P, not Q, R)
        rm3 = lambda p, q, r: maj(p, 1 - q, r)
        assert rm3(p_, 1, r) == (p_ & r) and rm3(p_, 0, r) == (p_ | r) and rm3(0, 1, r) == 0
        assert rm3(1, q_, 0) == 1 - q_
    n = 4
    for x, y in product(range(2**n), repeat=2):  # SRAM: bit-serial addition
        carry = total = 0
        for i in range(n):
            a, b = x >> i & 1, y >> i & 1
            both, neither = a & b, nor(a, b)  # what the two bit lines show
            half = nor(both, neither)
            total |= (half ^ carry) << i
            carry = both | (half & carry)
        assert total + (carry << n) == x + y
    print("  all hold")
    show("32-bit addition by NOR, steps", 32 * 9)
    show("... at 10 ns each", 32 * 9 * 10 / 1000, "us")
    show("... per addition with a million rows at once", 32 * 9 * 10e-9 / 1e6 * 1e12, "ps")
    show("column of 128 cells of 2 bits: largest sum", 128 * 3)
    show("... bits that the converter needs", log(128 * 3 + 1) / log(2))
    show("converter energy, 2 pJ, per 8 x 8 bit multiplication", 2 * 8 * 4 / 128, "pJ")


if __name__ == "__main__":
    for part in (electricity, bands, junctions, merit, gan, beyond, machines, logic, in_memory):
        part()
