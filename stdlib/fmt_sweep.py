#!/usr/bin/env python3
"""Write the same numbers with the stdlib's float writer and with printf, and diff the lines.

FmtF64 claims printf's rounding rule, and a claim like that is worth more as a number than
as a sentence: this builds one program that formats a few hundred values with FmtF64 and one
that formats the same values with "%.*f", runs both and counts the lines that differ.

    ./fmt_sweep.py
    ./fmt_sweep.py --values 500 --places 0,2,6
    ./fmt_sweep.py --exponent            # FmtF64Exp against "%.*e"
    ./fmt_sweep.py --wide --exponent     # the same, at both ends of the double range
    ./fmt_sweep.py --general --places 1,3,6,9   # FmtF64G against "%.*g"

The values are a fixed pseudo-random set plus the decimal halves that catch a rounding rule
out (0.5, 2.5, 3.5, 0.05, 0.15, 2.675, 1.005), so a run of the script answers the same thing
every time. Needs gcc and a built compiler, the same as run.sh.
"""
import argparse
import os
import random
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
COMPILER = os.environ.get("COMPILER", os.path.join(HERE, "..", "compiler", "target", "release", "holycpp"))

# Values whose double sits a hair away from an exact decimal half, which is where a writer
# that rounds from the double and printf, which converts exactly, can disagree.
HARD = [0.5, 1.5, 2.5, 3.5, -2.5, -3.5, 0.05, 0.15, 0.25, 2.675, 1.005, 9.995,
        0.999999, 99.9999, -0.0001, 1e-7]

# The ends of what a double can hold: the smallest subnormal, the largest value, and the
# powers of ten between them. --wide adds these, which is how the whole range gets measured.
WIDE = [5e-324, 2.2250738585072014e-308, 1e-300, 1e-100, 1e-30, 1e-10, 1e10, 1e30, 1e100,
        1e300, 1.7976931348623157e308, 6.02214076e23, -5e-324, -1e-300, -1e300]


def program(values, places, holy, exponent=False, general=False):
    # A 1e300 written out is 301 digits before the point, so the buffer has to hold that.
    lines = ['#include "std.HC"', 'U8 b[400];', 'I64 Main()', '{', '  MemInit();'] if holy else \
            ['#include <stdio.h>', 'static char b[400];', 'int main(void)', '{']
    for v in values:
        for p in places:
            if holy:
                if general:
                    call = "FmtF64G"
                elif exponent:
                    call = "FmtF64Exp"
                else:
                    call = "FmtF64"
                lines.append('  %s(b, %r, %d);' % (call, v, p))
                lines.append('  "%s\\n", b;')
            else:
                code = "g" if general else ("e" if exponent else "f")
                lines.append('  snprintf(b, sizeof b, "%%.%d%s", %r);' % (p, code, v))
                lines.append('  printf("%s\\n", b);')
    lines += ['  return 0;', '}']
    return "\n".join(lines) + "\n"


def shortest(values, args):
    """FmtF64Shortest against repr(), which is Python's shortest round-trip form.

    repr writes a float with a trailing .0 when it has no fraction (100.0) and this writer
    follows %g and writes 100, so the .0 is dropped from the expected line before comparing.
    """
    lines = ['#include "std.HC"', 'U8 b[400];', 'I64 Main()', '{', '  MemInit();']
    want = []
    for v in values:
        lines.append('  FmtF64Shortest(b, %r);' % v)
        lines.append('  "%s\\n", b;')
        text = repr(v)
        if text.endswith(".0"):
            text = text[:-2]
        want.append(text)
    lines += ['  return 0;', '}']
    with tempfile.TemporaryDirectory(prefix="holycpp-short-") as work:
        src = os.path.join(work, "short.HC")
        with open(src, "w") as f:
            f.write("\n".join(lines) + "\n")
        asm = os.path.join(work, "short.s")
        with open(asm, "w") as f:
            run = subprocess.run([COMPILER, "build", src, "--include", HERE],
                                 stdout=f, stderr=subprocess.PIPE, text=True)
        if run.returncode != 0:
            print("the compiler refused the check: %s" % run.stderr.strip().splitlines()[:2])
            return 1
        binary = os.path.join(work, "short")
        run = subprocess.run(["gcc", "-no-pie", "-o", binary, asm], capture_output=True, text=True)
        if run.returncode != 0:
            print("gcc refused: %s" % run.stderr.strip().splitlines()[:2])
            return 1
        got = subprocess.run([binary], capture_output=True, text=True).stdout.splitlines()
    if len(got) != len(want):
        print("the program printed %d lines, expected %d" % (len(got), len(want)))
        return 1
    bad = [(i, w, g) for i, (w, g) in enumerate(zip(want, got)) if w != g]
    for i, w, g in bad[:10]:
        print("differs: %r: repr %s, FmtF64Shortest %s" % (values[i], w, g))
    print("%d of %d shortest forms agree with repr" % (len(want) - len(bad), len(want)))
    return 1 if bad else 0


def parse_check(values, args):
    """FmtParseF64 against float(), over the same decimals written both ways.

    Each value is written as repr and as a fixed-point string with six places, then read back
    and written again in its shortest form, so a reader that lands on the wrong double shows up
    as a different shortest form rather than as a number that merely looks close.
    """
    texts = []
    for v in values:
        texts.append(repr(v))
        texts.append("%.6f" % v)
    lines = ['#include "std.HC"', 'U8 b[400];', 'I64 Main()', '{', '  MemInit();']
    want = []
    for t in texts:
        lines.append('  FmtF64Shortest(b, FmtParseF64("%s", NULL));' % t)
        lines.append('  "%s\\n", b;')
        text = repr(float(t))
        if text.endswith(".0"):
            text = text[:-2]
        want.append(text)
    lines += ['  return 0;', '}']
    with tempfile.TemporaryDirectory(prefix="holycpp-parse-") as work:
        src = os.path.join(work, "parse.HC")
        with open(src, "w") as f:
            f.write("\n".join(lines) + "\n")
        asm = os.path.join(work, "parse.s")
        with open(asm, "w") as f:
            run = subprocess.run([COMPILER, "build", src, "--include", HERE],
                                 stdout=f, stderr=subprocess.PIPE, text=True)
        if run.returncode != 0:
            print("the compiler refused the check: %s" % run.stderr.strip().splitlines()[:2])
            return 1
        binary = os.path.join(work, "parse")
        run = subprocess.run(["gcc", "-no-pie", "-o", binary, asm], capture_output=True, text=True)
        if run.returncode != 0:
            print("gcc refused: %s" % run.stderr.strip().splitlines()[:2])
            return 1
        got = subprocess.run([binary], capture_output=True, text=True).stdout.splitlines()
    if len(got) != len(want):
        print("the program printed %d lines, expected %d" % (len(got), len(want)))
        return 1
    bad = [(i, w, g) for i, (w, g) in enumerate(zip(want, got)) if w != g]
    for i, w, g in bad[:10]:
        print("differs: %r: float() %s, FmtParseF64 then FmtF64Shortest %s" % (texts[i], w, g))
    print("%d of %d parsed values agree with float()" % (len(want) - len(bad), len(want)))
    return 1 if bad else 0


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("--values", type=int, default=200)
    ap.add_argument("--places", default="0,1,2,3,4")
    ap.add_argument("--wide", action="store_true",
                    help="add the ends of the double range to the values")
    ap.add_argument("--exponent", action="store_true",
                    help="check FmtF64Exp against printf's %%.*e instead of FmtF64 against %%.*f")
    ap.add_argument("--general", action="store_true",
                    help="check FmtF64G against printf's %%.*g")
    ap.add_argument("--shortest", action="store_true",
                    help="check FmtF64Shortest against Python's repr, the shortest round-trip form")
    ap.add_argument("--parse", action="store_true",
                    help="check FmtParseF64 against Python's float() on the same decimal strings")
    args = ap.parse_args(argv[1:])
    places = [int(p) for p in args.places.split(",")]
    if not os.path.exists(COMPILER):
        raise SystemExit("no compiler at %s - build it first, or set COMPILER" % COMPILER)
    rng = random.Random(7)
    values = [round(rng.uniform(-1000, 1000), 6) for _ in range(args.values)] + HARD
    if args.wide:
        values = values + WIDE
    if args.shortest:
        return shortest(values, args)
    if args.parse:
        return parse_check(values, args)
    cases = len(values) * len(places)
    with tempfile.TemporaryDirectory(prefix="holycpp-fmt-") as work:
        src = os.path.join(work, "sweep.HC")
        cs = os.path.join(work, "sweep.c")
        with open(src, "w") as f:
            f.write(program(values, places, True, args.exponent, args.general))
        with open(cs, "w") as f:
            f.write(program(values, places, False, args.exponent, args.general))
        asm = os.path.join(work, "sweep.s")
        with open(asm, "w") as f:
            run = subprocess.run([COMPILER, "build", src, "--include", HERE],
                                 stdout=f, stderr=subprocess.PIPE, text=True)
        if run.returncode != 0:
            print("the compiler refused the sweep: %s" % run.stderr.strip().splitlines()[:2])
            return 1
        holy = os.path.join(work, "holy")
        twin = os.path.join(work, "twin")
        for cmd in (["gcc", "-no-pie", "-o", holy, asm], ["gcc", "-w", "-o", twin, cs]):
            run = subprocess.run(cmd, capture_output=True, text=True)
            if run.returncode != 0:
                print("gcc refused: %s" % run.stderr.strip().splitlines()[:2])
                return 1
        want = subprocess.run([twin], capture_output=True, text=True).stdout.splitlines()
        got = subprocess.run([holy], capture_output=True, text=True).stdout.splitlines()
    bad = [(i, w, g) for i, (w, g) in enumerate(zip(want, got)) if w != g]
    for i, w, g in bad[:10]:
        value = values[i // len(places)]
        place = places[i % len(places)]
        name = "FmtF64G" if args.general else ("FmtF64Exp" if args.exponent else "FmtF64")
        print("differs: %r at %d places: printf %s, %s %s" % (value, place, w, name, g))
    print("%d of %d cases agree with printf" % (cases - len(bad), cases))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
