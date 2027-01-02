#!/usr/bin/env python3
"""Write random HolyC-ish files and check the two lexers agree on every token.

corpus_check.py answers "do the two lexers agree on this file"; the corpus answers that for the
files TempleOS happens to contain. This answers it for text nobody chose, from a fixed seed, so
a run says the same thing every time and a disagreement is a named file with the tokens that
differ.

    ./lex_fuzz.py
    ./lex_fuzz.py --files 50 --tokens 60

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

NAMES = ["i", "total", "doc", "tmpde", "hash_table", "x1", "_tmp", "CBlkPool", "size", "n"]
TYPES = ["I64", "U8", "U32", "F64", "Bool", "U0", "CDoc", "CHashFun"]
NUMBERS = ["0", "1", "42", "0x1F", "0xff", "0b1011", "0o17", "123456789", "1.5", "0.125",
           "1e18", "2.5e-3", "3.0E+2", "1_000_000"]
OPERATORS = ["+", "-", "*", "/", "%", "=", "==", "!=", "<", ">", "<=", ">=", "&&", "||",
             "!", "~", "&", "|", "^", "<<", ">>", "+=", "-=", "*=", "/=", "%=", "&=", "|=",
             "^=", "++", "--", "->", ".", ",", ";", ":", "?", "(", ")", "[", "]", "{", "}",
             "`"]
STRINGS = ['"a"', '"hello, world"', '"tab\\there"', '"quote\\"inside"', '"back\\\\slash"',
           '"line\\n"', '""']
CHARS = ["'a'", "'\\\\n'", "'\\''", "'$$'", "'ab'"]
KEYWORDS = ["if", "else", "while", "for", "return", "switch", "case", "default", "break",
            "continue", "class", "union", "enum", "public", "extern", "import", "sizeof",
            "TRUE", "FALSE", "NULL", "goto", "do", "try", "catch"]
DIRECTIVES = ["#help_index \"Doc/Test\"", "#include \"x.HC\"", "#define FOO 1",
              "#ifdef HC_STD_HC", "#endif", "#if 1"]


def expression(rng, depth=0):
    """A run of tokens that looks like code without needing to parse as any."""
    kind = rng.random()
    if kind < 0.25:
        return rng.choice(NUMBERS)
    if kind < 0.45:
        return rng.choice(NAMES)
    if kind < 0.55:
        return rng.choice(STRINGS)
    if kind < 0.62:
        return rng.choice(CHARS)
    if kind < 0.72:
        return rng.choice(TYPES) + " " + rng.choice(NAMES)
    if kind < 0.82 and depth < 2:
        return "%s %s %s" % (expression(rng, depth + 1), rng.choice(OPERATORS[:20]),
                             expression(rng, depth + 1))
    if kind < 0.9 and depth < 2:
        return "%s(%s)" % (rng.choice(NAMES), expression(rng, depth + 1))
    return rng.choice(KEYWORDS)


def program(rng, tokens):
    out = []
    if rng.random() < 0.5:
        out.append(rng.choice(DIRECTIVES))
    n = 0
    while n < tokens:
        roll = rng.random()
        if roll < 0.1:
            out.append("// a comment with $LK,\"DocPrint\",A=\"MN:DocPrint\"$ in it")
        elif roll < 0.18:
            out.append("/* a block comment\n   over two lines */")
        elif roll < 0.28:
            out.append(rng.choice(TYPES) + " " + rng.choice(NAMES) + " = " +
                       expression(rng) + ";")
        elif roll < 0.4:
            out.append("U0 F%d()" % n)
            out.append("{")
            out.append("  " + expression(rng) + ";")
            out.append("}")
        else:
            out.append(expression(rng) + ";")
        n += 1
    return "\n".join(out) + "\n"


def main(argv):
    ap = argparse.ArgumentParser()
    ap.add_argument("--files", type=int, default=20)
    ap.add_argument("--tokens", type=int, default=30)
    args = ap.parse_args(argv[1:])
    if not os.path.exists(COMPILER):
        raise SystemExit("no compiler at %s - build it first, or set COMPILER" % COMPILER)
    rng = random.Random(3)
    with tempfile.TemporaryDirectory(prefix="holycpp-fuzz-") as work:
        paths = []
        for i in range(args.files):
            path = os.path.join(work, "fuzz%03d.HC" % i)
            with open(path, "w") as f:
                f.write(program(rng, args.tokens))
            paths.append(path)
        run = subprocess.run([sys.executable, os.path.join(HERE, "corpus_check.py")] + paths,
                             capture_output=True, text=True)
    lines = run.stdout.splitlines()
    bad = [line for line in lines if line.startswith("FAIL")]
    for line in bad[:10]:
        print(line)
    for line in lines:
        if line.startswith("     "):
            print(line)
    if not lines:
        print("corpus_check.py printed nothing: %s" % run.stderr.strip()[:300])
        return 1
    print("%d of %d random files tokenize the same in both lexers" %
          (args.files - len(bad), args.files))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
