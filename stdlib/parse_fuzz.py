#!/usr/bin/env python3
"""Write random HolyC-ish programs and compare the two parsers' counts on them.

parse_check.py answers "do the two parsers count this file the same"; the corpus answers that
for the files TempleOS happens to contain. This answers it for programs nobody chose, from a
fixed seed, so a run says the same thing every time and a disagreement names the file.

    ./parse_fuzz.py
    ./parse_fuzz.py --files 30 --statements 12

Needs gcc and a built compiler, the same as run.sh.
"""
import argparse
import os
import random
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
COMPILER = os.environ.get("COMPILER", os.path.join(HERE, "..", "compiler", "target", "release", "holycpp"))

NAMES = ["i", "j", "total", "doc", "n", "size", "tmp", "count"]
TYPES = ["I64", "U8", "U32", "F64", "Bool"]


def value(rng):
    roll = rng.random()
    if roll < 0.3:
        return str(rng.randrange(0, 1000))
    if roll < 0.45:
        return "%d.%d" % (rng.randrange(0, 100), rng.randrange(0, 100))
    if roll < 0.6:
        return rng.choice(NAMES)
    if roll < 0.75:
        return "%s(%s)" % (rng.choice(["F", "G", "Size", "StrLen"]), value(rng))
    if roll < 0.8:
        return "%s[%s]" % (rng.choice(NAMES), value(rng))
    if roll < 0.84:
        return "doc.%s" % rng.choice(["a", "b", "next", "size"])
    if roll < 0.85:
        return "doc->%s" % rng.choice(["a", "b", "next", "size"])
    if roll < 0.86:
        return "doc->next->a"
    if roll < 0.87:
        return "G(%s).a" % value(rng)
    if roll < 0.875:
        return "t[%s].b" % value(rng)
    if roll < 0.9:
        return "sizeof(%s)" % rng.choice(["I64", "CDoc", "Big", "U8"])
    if roll < 0.93:
        return "(%s)%s" % (rng.choice(TYPES), value(rng))
    if roll < 0.96:
        return "(%s) ? (%s) : (%s)" % (value(rng), value(rng), value(rng))
    if roll < 0.98:
        return "fp(%s)" % value(rng)
    return "%s %s %s" % (value(rng), rng.choice(["+", "-", "*", "/", "<", ">", "==", "!=", "&&", "||", "&", "|", "^", "<<", ">>"]), value(rng))


def statement(rng, depth):
    roll = rng.random()
    if depth < 3 and roll < 0.15:
        return "if (%s)\n  %s" % (value(rng), statement(rng, depth + 1))
    if depth < 3 and roll < 0.25:
        return "if (%s) {\n%s\n} else {\n%s\n}" % (value(rng), block(rng, depth + 1), block(rng, depth + 1))
    if depth < 3 and roll < 0.32:
        return "while (%s) {\n%s\n}" % (value(rng), block(rng, depth + 1))
    if depth < 3 and roll < 0.38:
        return "for (i = 0; i < %s; i++) {\n%s\n}" % (value(rng), block(rng, depth + 1))
    if depth < 3 and roll < 0.44:
        return "switch (%s) {\n  case 1:\n    %s\n  default:\n    %s\n}" % (
            value(rng), statement(rng, depth + 1), statement(rng, depth + 1))
    if roll < 0.52:
        return "%s %s = %s;" % (rng.choice(TYPES), rng.choice(NAMES), value(rng))
    if roll < 0.5:
        return "do {\n%s\n} while (%s);" % (block(rng, depth + 1), value(rng))
    if roll < 0.52:
        return "lbl%d:\n  %s" % (rng.randrange(0, 100), statement(rng, depth + 1))
    if roll < 0.535:
        return "goto lbl%d;" % rng.randrange(0, 100)
    if roll < 0.545:
        return "for (I64 k = 0; k < %s; k++) {\n%s\n}" % (value(rng), block(rng, depth + 1))
    if roll < 0.555:
        return "%s = (%s, %s);" % (rng.choice(NAMES), value(rng), value(rng))
    if roll < 0.56:
        return "MYINT m%d;" % rng.randrange(0, 100)
    if roll < 0.565:
        return "I64 e%d[GREEN];" % rng.randrange(0, 100)
    if roll < 0.57:
        return "switch (%s) {\n  case 1...5:\n    %s\n  case 9:\n    %s\n}" % (
            value(rng), statement(rng, depth + 1), statement(rng, depth + 1))
    if roll < 0.575:
        return "try {\n%s\n} catch\n  %s" % (block(rng, depth + 1), statement(rng, depth + 1))
    if roll < 0.58:
        return "%s %s, %s;" % (rng.choice(TYPES), rng.choice(NAMES), rng.choice(NAMES))
    if roll < 0.58:
        return "I64 t[3] = {1,2,3};"
    if roll < 0.6:
        return "I64 u[2] = 1,2;"
    if roll < 0.62:
        return "I64 (*fp)(I64) = mk;"
    if roll < 0.63:
        return "I64 m[2][2] = {{1,2},{3,4}};"
    if roll < 0.64:
        return "U8 *s = \"some text\";"
    if roll < 0.65:
        return "switch [%s] {\n  case 1:\n    %s\n  default:\n    %s\n}" % (
            value(rng), statement(rng, depth + 1), statement(rng, depth + 1))
    if roll < 0.64:
        return "return %s;" % value(rng)
    if roll < 0.68:
        return "%s %s= %s;" % (rng.choice(NAMES), rng.choice(["+", "-", "*", "/", "&", "|"]), value(rng))
    if roll < 0.72:
        return "%s++;" % rng.choice(NAMES)
    if roll < 0.76:
        # A comment is not a statement: it cannot be the body of an if, so it rides along on
        # one instead of standing alone.
        return "%s = %s; // a comment" % (rng.choice(NAMES), value(rng))
    return "%s = %s;" % (rng.choice(NAMES), value(rng))


def block(rng, depth):
    return "\n".join("  " * depth + statement(rng, depth) for _ in range(rng.randrange(1, 4)))


CLASSES = [
    "class CTest\n{\n  I64 a, b;\n  U8 *name;\n  CTest *next;\n};\n",
    "class CPoint\n{\n  F64 x, y;\n};\n",
    "typedef I64 MYINT;\n",
    "enum EColor {RED=1, GREEN, BLUE};\n",
]


def program(rng, statements):
    out = []
    if rng.random() < 0.5:
        out.append(rng.choice(CLASSES))
    if rng.random() < 0.4:
        out.append('#help_index "Fuzz/Test"')
    if rng.random() < 0.3:
        out.append("#define FUZZ_ONE 1")
    if rng.random() < 0.3:
        out.append("U8 *fuzz_name = \"fuzz\";")
        out.append("")
    for f in range(rng.randrange(1, 4)):
        out.append("%s F%d(%s a, %s b)" % (rng.choice(TYPES), f, rng.choice(TYPES), rng.choice(TYPES)))
        out.append("{")
        for _ in range(statements):
            out.append("  " + statement(rng, 1))
        out.append("}")
        out.append("")
    return "\n".join(out) + "\n"


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("--files", type=int, default=20)
    ap.add_argument("--statements", type=int, default=8)
    ap.add_argument("--seed", type=int, default=5)
    args = ap.parse_args(argv[1:])
    if not os.path.exists(COMPILER):
        raise SystemExit("no compiler at %s - build it first, or set COMPILER" % COMPILER)
    rng = random.Random(args.seed)
    with tempfile.TemporaryDirectory(prefix="holycpp-pfuzz-") as work:
        paths = []
        for i in range(args.files):
            path = os.path.join(work, "pfuzz%03d.HC" % i)
            with open(path, "w") as f:
                f.write(program(rng, args.statements))
            paths.append(path)
        run = subprocess.run([sys.executable, os.path.join(HERE, "parse_check.py")] + paths,
                             capture_output=True, text=True)
    lines = run.stdout.splitlines()
    for line in lines:
        if not line.startswith("ok"):
            print(line)
    agree = len([line for line in lines if line.startswith("ok")])
    if not lines:
        print("parse_check.py printed nothing: %s" % run.stderr.strip()[:300])
        return 1
    print("%d of %d random programs parse to the same counts" % (agree, args.files))
    return 0 if agree == args.files else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
