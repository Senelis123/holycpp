#!/usr/bin/env python3
"""Differential tester: one random program, written twice - once in HolyC and
once in C - both built and run, their exit codes compared. Any difference is a
silent wrong answer in the compiler, which is the thing this project refuses to
have.

The generator stays inside well-defined C: no signed overflow (values are masked
into a 32-bit range after each step), no shift past the width, no division by a
value that could be zero, no uninitialised reads, no out-of-bounds indexing.

Usage: diffgen.py <count> [seed]
"""
import os
import random
import subprocess
import sys

HOLYC = os.environ.get(
    "COMPILER",
    os.path.join(os.path.dirname(os.path.abspath(__file__)),
                 "..", "compiler", "target", "release", "holycpp"))
OUT = os.environ.get("DIFFGEN_OUT", "/tmp/diffgen")

INT_TYPES = ["I64", "U8", "U16", "U32", "U64", "I8", "I16", "I32"]
MASK32 = "(0x7FFFFFFF)"


class Gen:
    def __init__(self, rng):
        self.rng = rng
        self.lines = []
        self.ints = []      # names of integer variables
        self.floats = []    # names of float variables
        self.arrays = []    # names of integer arrays
        self.classes = []   # (name, [field names])

    def emit(self, text):
        self.lines.append("  " + text)

    def expr_int(self, depth=0):
        r = self.rng
        choices = ["var", "var", "const", "bin", "bin", "cast", "call"]
        if depth > 2:
            choices = ["var", "const"]
        kind = r.choice(choices)
        if kind == "var" and self.ints:
            return r.choice(self.ints)
        if kind == "const":
            # `(I64)123`, not `123`: a bare literal is an `int` in C and an `I64`
            # in HolyC, and `U32 - 938` wraps in one and not the other. This is a
            # difference between the languages, not a compiler bug, so the
            # generator spells the type out and compares like with like.
            return "(I64)%d" % r.randrange(0, 1000)
        if kind == "cast" and self.ints:
            t = r.choice(INT_TYPES)
            return "(%s)%s" % (t, r.choice(self.ints))
        if kind == "call" and self.classes:
            name, fields = r.choice(self.classes)
            return "mk%s(%s,%s).%s" % (name, self.expr_int(depth + 1),
                                       self.expr_int(depth + 1),
                                       r.choice(fields))
        if kind == "bin" and self.ints:
            op = r.choice(["+", "-", "*", "&", "|", "^", "<<", ">>", "%", "/"])
            a = self.expr_int(depth + 1)
            b = self.expr_int(depth + 1)
            # Both operands are cast to a 64-bit type, because the two languages
            # do not agree on a mixed one: C's `int` is 32 bits and HolyC's is 64,
            # so `U32 - 938` wraps in C and does not in HolyC, and an unsigned
            # operand makes a C division unsigned where HolyC's stays signed. That
            # is a difference between the languages, not a compiler bug, so the
            # generator spells the operand type out and compares like with like.
            if op in ("<<", ">>"):
                return "(((U64)%s) %s ((U64)(%s) & 15))" % (a, op, b)
            if op in ("/", "%"):
                return "(((I64)%s) %s (((I64)(%s) & 31) + 1))" % (a, op, b)
            return "(((I64)%s) %s ((I64)%s))" % (a, op, b)
        return "7"

    def expr_float(self, depth=0):
        r = self.rng
        choices = ["var", "var", "const", "bin", "int"]
        if depth > 2:
            choices = ["var", "const"]
        kind = r.choice(choices)
        if kind == "var" and self.floats:
            return r.choice(self.floats)
        if kind == "const":
            return "%d.5" % r.randrange(0, 50)
        if kind == "int" and self.ints:
            return "(F64)%s" % r.choice(self.ints)
        if kind == "bin" and self.floats:
            op = r.choice(["+", "-", "*"])
            return "((%s) %s (%s))" % (self.expr_float(depth + 1), op,
                                       self.expr_float(depth + 1))
        return "1.5"

    def build(self):
        r = self.rng
        nints = r.randrange(2, 6)
        nfloats = r.randrange(1, 4)
        nclasses = r.randrange(0, 3)
        for i in range(nints):
            self.ints.append("a%d" % i)
        for i in range(nfloats):
            self.floats.append("f%d" % i)
        # classes with two integer fields and one double field
        for i in range(nclasses):
            fields = ["x", "y"]
            self.classes.append(("C%d" % i, fields))
        self.lines.append("")
        # A class with an array field, and a pointer field: both are copied as part of
        # the class, and a copy that wrote a whole word would trample the bytes after
        # the element.
        self.emit("class Q")
        self.emit("{")
        self.emit("  I64 qn;")
        self.emit("  U8 qb[3];")
        self.emit("};")
        self.lines.append("")
        # A union inside a class, and an array of unions inside another class: the
        # layout of the outer type depends on the alignment of the inner one.
        self.emit("union UU")
        self.emit("{")
        self.emit("  I64 i;")
        self.emit("  F64 f;")
        self.emit("};")
        self.emit("class CU")
        self.emit("{")
        self.emit("  union UU u;")
        self.emit("  I64 tag;")
        self.emit("};")
        self.emit("class CA")
        self.emit("{")
        self.emit("  union UU arr[2];")
        self.emit("  I64 n;")
        self.emit("};")
        self.lines.append("")
        # Narrow signed fields: each read has to sign-extend from its own width, and a
        # read-modify-write has to store back only that width.
        self.emit("class NS")
        self.emit("{")
        self.emit("  I8 na;")
        self.emit("  I16 nb;")
        self.emit("  I32 nc;")
        self.emit("  I64 nd;")
        self.emit("};")
        self.lines.append("")
        # A union: three views of the same eight bytes. Layout is the one thing a union
        # cannot get wrong quietly, because the wrong offset reads a different number
        # rather than a slightly different one.
        self.emit("union UV")
        self.emit("{")
        self.emit("  I64 i;")
        self.emit("  F64 f;")
        self.emit("  U8 b[8];")
        self.emit("};")
        self.lines.append("")
        # A class of twelve bytes: nine to sixteen bytes are the ones the C ABI hands
        # over in two registers, which is where a result passed straight to the next
        # call lost its second word.
        self.emit("class W")
        self.emit("{")
        self.emit("  I64 x;")
        self.emit("  U8 wa;")
        self.emit("  U8 wb;")
        self.emit("  U8 wc;")
        self.emit("  U8 wd;")
        self.emit("};")
        self.emit("W mw(I64 v)")
        self.emit("{")
        self.emit("  W w;")
        self.emit("  w.x=v;")
        self.emit("  w.wa=1;")
        self.emit("  w.wb=2;")
        self.emit("  w.wc=3;")
        self.emit("  w.wd=4;")
        self.emit("  return w;")
        self.emit("}")
        self.emit("I64 tw(W w)")
        self.emit("{")
        self.emit("  return w.x*10+w.wa+w.wb+w.wc+w.wd;")
        self.emit("}")
        self.lines.append("")
        # A three-byte class. The classes above are twenty-four bytes and are copied
        # through the memory path; a small class is copied through the register path,
        # and that is where a whole-word copy overran the bytes after it. Its fields
        # are `U8`, so its size is 3 and no register width matches it.
        self.emit("class S")
        self.emit("{")
        self.emit("  U8 pa;")
        self.emit("  U8 pb;")
        self.emit("  U8 pc;")
        self.emit("};")
        self.lines.append("")
        for i in range(nints):
            t = r.choice(INT_TYPES)
            self.emit("%s %s = %d;" % (t, "a%d" % i, r.randrange(0, 500)))
        for i in range(nfloats):
            self.emit("F64 f%d = %d.25;" % (i, r.randrange(0, 50)))
        for i in range(nclasses):
            self.emit("")
            self.emit("class C%d" % i)
            self.emit("{")
            self.emit("  I64 x;")
            self.emit("  I64 y;")
            self.emit("  F64 w;")
            self.emit("};")
            self.emit("")
            self.emit("C%d mkC%d(I64 p, I64 q)" % (i, i))
            self.emit("{")
            self.emit("  C%d c;" % i)
            self.emit("  c.x=p;")
            self.emit("  c.y=q;")
            self.emit("  c.w=1.5;")
            self.emit("  return c;")
            self.emit("}")
        # A global class instance and a global double array: both live in the data
        # section, which is a different path from a local in a frame.
        if nclasses > 0:
            self.emit("C0 gc;")
            self.emit("C0 gca[2];")
        self.emit("F64 gfarr[3];")
        self.lines.append("")
        if nclasses > 0:
            # A pointer to a class, returned from a call: a switch on a field of what it
            # points at reaches the field through the returned address.
            self.emit("C0 *rowp(I64 i)")
            self.emit("{")
            self.emit("  return &gca[i & 1];")
            self.emit("}")
        if nclasses > 0:
            # A class value returned from a recursive call: the frame of the recursive
            # step holds a class argument and a class local at the same time.
            # A two-word class argument in the sixth slot: the first word takes the
            # last integer register and the second goes on the stack, so a backend that
            # places the whole class in registers or the whole class on the stack
            # disagrees with the callee.
            # Two class arguments where the callee mutates its own copy of the first:
            # a backend that hands the callee the caller's slot writes through it.
            self.emit("I64 twoc(C0 a, C0 b)")
            self.emit("{")
            self.emit("  a.x = a.x + 10;")
            self.emit("  return a.x + b.x;")
            self.emit("}")
            self.emit("I64 spill6(I64 p1, I64 p2, I64 p3, I64 p4, I64 p5, C0 t, I64 p7)")
            self.emit("{")
            self.emit("  return p1 + p2*2 + p3*3 + p4*4 + p5*5 + t.x*6 + t.y*7 + p7*8;")
            self.emit("}")
            self.emit("C0 rstep(C0 p, I64 n)")
            self.emit("{")
            self.emit("  if (n <= 0) return p;")
            self.emit("  C0 q;")
            self.emit("  q.x = p.x + p.y;")
            self.emit("  q.y = p.x;")
            self.emit("  q.w = p.w;")
            self.emit("  return rstep(q, n - 1);")
            self.emit("}")
            self.lines.append("")
        # Real functions with parameters, locals and returns, so the calling
        # convention and the frame are exercised by random code and not only by
        # the hand-written probes.
        self.lines.append("")
        self.emit("I64 fi(I64 p, F64 q)")
        self.emit("{")
        self.emit("  I64 t = p & %s;" % MASK32)
        self.emit("  F64 u = q * 2.0;")
        self.emit("  t = (t + (I64)u) & %s;" % MASK32)
        self.emit("  return t;")
        self.emit("}")
        self.lines.append("")
        # A second `I64 (I64, F64)` function, so a table of function addresses can
        # hold two that do different things: a table of the same address twice
        # would not show a wrong element being called.
        self.emit("I64 fj(I64 p, F64 q)")
        self.emit("{")
        self.emit("  return (p + 7 + (I64)(q * 3.0)) & %s;" % MASK32)
        self.emit("}")
        self.lines.append("")
        self.emit("F64 ff(F64 a, I64 b)")
        self.emit("{")
        self.emit("  F64 s = a + (F64)(b & 63);")
        self.emit("  if (s > 100.0)")
        self.emit("  {")
        self.emit("    s = s - 50.0;")
        self.emit("  }")
        self.emit("  return s;")
        self.emit("}")
        self.lines.append("")
        self.emit("I64 rec(I64 n)")
        self.emit("{")
        self.emit("  if (n <= 0)")
        self.emit("  {")
        self.emit("    return 1;")
        self.emit("  }")
        self.emit("  return (n + rec(n - 1)) & %s;" % MASK32)
        self.emit("}")
        if self.classes:
            name, fields = self.classes[0]
            self.lines.append("")
            self.emit("I64 fc%d(%s c)" % (0, name))
            self.emit("{")
            self.emit("  I64 t = c.x + c.y;")
            self.emit("  t = t + (I64)c.w;")
            self.emit("  return t & %s;" % MASK32)
            self.emit("}")
        # A class holding a function pointer, called through the field: the shape
        # the ABI probe covers by hand.
        # Narrow parameter and return types, and a class with a byte field next to
        # a 64-bit one: the generator's functions were all `I64`/`F64`.
        self.lines.append("")
        self.emit("U8 retn(I64 x)")
        self.emit("{")
        self.emit("  return (U8)(x & 255);")
        self.emit("}")
        self.lines.append("")
        self.emit("I64 narrow(U8 a, I16 b)")
        self.emit("{")
        self.emit("  I64 t = (I64)a + (I64)b;")
        self.emit("  t = t + (I64)(a * 3);")
        self.emit("  return t & %s;" % MASK32)
        self.emit("}")
        self.lines.append("")
        self.emit("class N")
        self.emit("{")
        self.emit("  I64 a;")
        self.emit("  U8 b;")
        self.emit("};")
        # `F64`-heavy shapes: a function pointer with two doubles, a class of two
        # doubles passed by value, and a double array summed with an `I64` index.
        self.lines.append("")
        self.emit("class D2")
        self.emit("{")
        self.emit("  F64 a;")
        self.emit("  F64 b;")
        self.emit("};")
        self.lines.append("")
        self.emit("F64 sumd2(D2 d)")
        self.emit("{")
        self.emit("  return d.a + d.b;")
        self.emit("}")
        self.lines.append("")
        self.emit("F64 dadd(F64 a, F64 b)")
        self.emit("{")
        self.emit("  return a + b;")
        self.emit("}")
        self.lines.append("")
        self.emit("class H")
        self.emit("{")
        self.emit("  I64 (*fp)(I64);")
        self.emit("  I64 tag;")
        self.emit("};")
        self.lines.append("")
        self.emit("I64 Twice(I64 x)")
        self.emit("{")
        self.emit("  return (x * 2) & %s;" % MASK32)
        self.emit("}")
        self.lines.append("")
        self.emit("I64 main()")
        self.emit("{")
        # Thirty to sixty statements, not twenty to thirty: a longer program puts more
        # of the shapes in one frame, which is where an interaction shows up. Sixty to
        # ninety was run by hand at seed 500000 with no disagreement, and the longer
        # default found nothing new either - it is here so a future run searches wider.
        for step in range(r.randrange(30, 61)):
            kind = r.choice(["assign_int", "assign_float", "if", "loop",
                             "array", "class", "call", "ptr", "while",
                             "dowhile", "switch", "string", "nested",
                             "mixed", "fall", "nestedloop", "ptrptr",
                             "ptrfield", "sizeof", "udiv", "chain",
                             "fncall", "fncall", "recursion", "recursion",
                             "fptr", "fnptr", "classarray", "deepnest", "conv",
                             "conv", "switchdefault", "nestedbreak",
                             "classarrayptr", "classfptr", "floatmix",
                             "narrowcall", "narrowfield", "fieldptr",
                             "strread", "fpfloat", "dclass", "darray",
                             "castchain", "fptrtable", "smallclass",
                             "classresultarg", "classwitharray",
                             "classternary", "classchain",
                             "derefarg", "rowptr", "mixclass",
                             "fpclassret", "deepwalk",
                             "udivfield", "swfield",
                             "ptrdiff", "shfield",
                             "ptrassign", "reclass",
                             "argspill", "fprint",
                             "swcall", "loopclass", "tern3", "twoclass",
                             "unionmix", "narrowsigned",
                             "globalclass", "globalfloat",
                             "sdivfield", "callmember",
                             "arrayptr", "callidx",
                             "unionnest", "bitops",
                             "compound", "assignarg", "callinprint",
                             "swcallptr", "callindex", "initcall", "fieldcall",
                             "ternclassarg", "looptclass"])
            if kind == "assign_int" and self.ints:
                self.emit("%s = (%s) & %s;" % (r.choice(self.ints),
                                               self.expr_int(), MASK32))
            elif kind == "assign_float" and self.floats:
                self.emit("%s = %s;" % (r.choice(self.floats), self.expr_float()))
            elif kind == "if" and self.ints:
                self.emit("if ((I64)%s > %s)" % (r.choice(self.ints), self.expr_int()))
                self.emit("{")
                self.emit("  %s = %s;" % (r.choice(self.ints), self.expr_int()))
                self.emit("}")
                self.emit("else")
                self.emit("{")
                self.emit("  %s = %s;" % (r.choice(self.ints), self.expr_int()))
                self.emit("}")
            elif kind == "loop" and self.ints:
                v = "i%d" % step
                self.emit("for (I64 %s=0; %s<%d; %s=%s+1)" %
                          (v, v, r.randrange(1, 5), v, v))
                self.emit("{")
                self.emit("  %s = (%s + %s) & %s;" % (r.choice(self.ints),
                                                      r.choice(self.ints), v, MASK32))
                self.emit("}")
            elif kind == "array":
                name = "arr%d" % step
                idx = "k%d" % step
                self.arrays.append(name)
                self.emit("I64 %s[4]={1,2,3,4};" % name)
                self.emit("I64 %s = 0;" % idx)
                self.emit("%s = (%s) & 3;" % (idx, self.expr_int()))
                self.emit("%s[%s] = %s;" % (name, idx, self.expr_int()))
                self.emit("%s = %s[%s] + %s;" % (r.choice(self.ints), name,
                                                 idx, self.expr_int()))
            elif kind == "class" and self.classes:
                name, fields = r.choice(self.classes)
                self.emit("%s v%s=mk%s(%s,%s);" % (name, step, name,
                                                   self.expr_int(), self.expr_int()))
                self.emit("%s = v%s.x + v%s.y;" % (r.choice(self.ints), step, step))
            elif kind == "call" and self.classes:
                name, fields = r.choice(self.classes)
                self.emit("%s = mk%s(%s,%s).%s;" % (r.choice(self.ints), name,
                                                    self.expr_int(),
                                                    self.expr_int(),
                                                    r.choice(fields)))
            elif kind == "ptr":
                name = "pa%d" % step
                idx = "pi%d" % step
                self.emit("I64 %s[4]={5,6,7,8};" % name)
                self.emit("I64 *pp%d = %s;" % (step, name))
                self.emit("I64 %s = 0;" % idx)
                self.emit("%s = (%s) & 3;" % (idx, self.expr_int()))
                self.emit("%s = (*(pp%d + %s)) + %s;" %
                          (r.choice(self.ints), step, idx, self.expr_int()))
            elif kind == "while":
                v = "w%d" % step
                self.emit("I64 %s = 0;" % v)
                self.emit("while (%s < %d)" % (v, r.randrange(1, 5)))
                self.emit("{")
                self.emit("  %s = %s + 1;" % (v, v))
                self.emit("  %s = (%s + %s) & %s;" % (r.choice(self.ints),
                                                      r.choice(self.ints), v, MASK32))
                self.emit("}")
            elif kind == "dowhile":
                v = "d%d" % step
                self.emit("I64 %s = 0;" % v)
                self.emit("do")
                self.emit("{")
                self.emit("  %s = %s + 1;" % (v, v))
                self.emit("  %s = (%s + %s) & %s;" % (r.choice(self.ints),
                                                      r.choice(self.ints), v, MASK32))
                self.emit("} while (%s < %d);" % (v, r.randrange(1, 4)))
            elif kind == "switch":
                v = "s%d" % step
                self.emit("I64 %s = %s;" % (v, self.expr_int()))
                self.emit("%s = %s & 3;" % (v, v))
                self.emit("switch (%s)" % v)
                self.emit("{")
                for c in range(3):
                    self.emit("  case %d:" % c)
                    self.emit("    %s = %s;" % (r.choice(self.ints), self.expr_int()))
                    self.emit("    break;")
                self.emit("  default:")
                self.emit("    %s = %s;" % (r.choice(self.ints), self.expr_int()))
                self.emit("}")
            elif kind == "string":
                v = "si%d" % step
                text = r.choice(["hello", "templeos", "holyc", "abc"])
                self.emit('U8 *sp%d = "%s";' % (step, text))
                self.emit("I64 %s = %s & 3;" % (v, self.expr_int()))
                self.emit("%s = %s + (I64)sp%d[%s];" % (r.choice(self.ints), r.choice(self.ints), step, v))
            elif kind == "nested" and self.classes:
                name, fields = r.choice(self.classes)
                self.emit("%s = mk%s(mk%s(%s,%s).x, %s).y;" %
                          (r.choice(self.ints), name, name, self.expr_int(),
                           self.expr_int(), self.expr_int()))
            elif kind == "fnptr":
                # A call through a function pointer converts its arguments to the
                # parameter types the declarator wrote, and this shape hands two
                # integers to two `F64` parameters: the compiler passed them in
                # integer registers and `dp(7,1.25)` printed 1.250000 where C prints
                # 8.250000, which no shape here could catch until now.
                v = "fp%d" % step
                self.emit("F64 (*%s)(F64,F64) = dadd;" % v)
                self.emit("%s = ((I64)%s(%s, %s)) & %s;" %
                          (r.choice(self.ints), v, self.expr_int(),
                           self.expr_int(), MASK32))
            elif kind == "mixed":
                a = r.choice(INT_TYPES)
                b = r.choice(INT_TYPES)
                op = r.choice(["+", "*", "-", "&", "|"])
                self.emit("%s = ((%s)%s %s (%s)%s) & %s;" %
                          (r.choice(self.ints), a, r.choice(self.ints), op, b,
                           r.choice(self.ints), MASK32))
            elif kind == "fall":
                # `fs%d`, not `f%d`: a local named `f%d` shadows the global double
                # of that name, and every later shape that treats it as a float
                # then reads an integer. That collision is what made the first
                # F64-heavy run report mismatches.
                v = "fs%d" % step
                self.emit("I64 %s = %s & 3;" % (v, self.expr_int()))
                self.emit("switch (%s)" % v)
                self.emit("{")
                self.emit("  case 0:")
                self.emit("    %s = %s;" % (r.choice(self.ints), self.expr_int()))
                self.emit("  case 1:")
                self.emit("    %s = %s;" % (r.choice(self.ints), self.expr_int()))
                self.emit("    break;")
                self.emit("  default:")
                self.emit("    %s = %s;" % (r.choice(self.ints), self.expr_int()))
                self.emit("}")
            elif kind == "nestedloop":
                a = "n%d" % step
                b = "m%d" % step
                self.emit("I64 %s = 0;" % a)
                self.emit("for (I64 %s=0; %s<3; %s=%s+1)" % (a, a, a, a))
                self.emit("{")
                self.emit("  for (I64 %s=0; %s<3; %s=%s+1)" % (b, b, b, b))
                self.emit("  {")
                self.emit("    if (%s == 1) continue;" % b)
                self.emit("    if (%s == 2) break;" % a)
                self.emit("    %s = (%s + %s) & %s;" % (r.choice(self.ints),
                                                         r.choice(self.ints), b, MASK32))
                self.emit("  }")
                self.emit("}")
            elif kind == "ptrptr":
                v = "v%d" % step
                self.emit("I64 %s = %s & 1023;" % (v, self.expr_int()))
                self.emit("I64 *p%d = &%s;" % (step, v))
                self.emit("I64 **q%d = &p%d;" % (step, step))
                self.emit("%s = (%s) + (**q%d) + (*(*q%d));" %
                          (r.choice(self.ints), r.choice(self.ints), step, step))
            elif kind == "ptrfield" and self.classes:
                name, fields = r.choice(self.classes)
                self.emit("%s cv%d;" % (name, step))
                self.emit("%s *cp%d = &cv%d;" % (name, step, step))
                self.emit("cp%d->x = %s;" % (step, self.expr_int()))
                self.emit("cp%d->y = cp%d->x + %s;" % (step, step, self.expr_int()))
                self.emit("%s = cv%d.x + cv%d.y;" % (r.choice(self.ints), step, step))
            elif kind == "sizeof":
                name, fields = r.choice(self.classes) if self.classes else (None, None)
                if name is not None and r.random() < 0.5:
                    self.emit("%s = %s + (I64)sizeof(%s);" % (r.choice(self.ints),
                                                              r.choice(self.ints), name))
                else:
                    t = r.choice(["I64", "U8", "U16", "U32", "U64", "F64"])
                    self.emit("%s = %s + (I64)sizeof(%s);" % (r.choice(self.ints),
                                                              r.choice(self.ints), t))
            elif kind == "udiv":
                op = r.choice(["/", "%"])
                self.emit("%s = ((U64)%s %s ((U64)(%s & 31) + 1)) & %s;" %
                          (r.choice(self.ints), self.expr_int(), op,
                           self.expr_int(), MASK32))
            elif kind == "chain":
                self.emit("%s = (((I64)%s < (I64)%s) < (I64)%s) + %s;" %
                          (r.choice(self.ints), r.choice(self.ints),
                           self.expr_int(), self.expr_int(), self.expr_int()))
            elif kind == "fncall":
                pick = r.randrange(0, 3)
                if pick == 0:
                    # an argument that is itself a call
                    self.emit("%s = fi(fi(%s, %s.5), %s.5) & %s;" %
                              (r.choice(self.ints), self.expr_int(),
                               r.randrange(0, 20), r.randrange(0, 20), MASK32))
                elif pick == 1:
                    self.emit("%s = (I64)ff(%s.25, %s) & %s;" %
                              (r.choice(self.ints), r.randrange(0, 50),
                               self.expr_int(), MASK32))
                elif self.classes:
                    name, fields = self.classes[0]
                    self.emit("%s = fc0(mk%s(%s, %s));" %
                              (r.choice(self.ints), name, self.expr_int(),
                               self.expr_int()))
                else:
                    self.emit("%s = fi(%s, 1.5);" % (r.choice(self.ints),
                                                     self.expr_int()))
            elif kind == "fpfloat" and self.floats:
                # a function pointer taking two doubles and returning one
                self.emit("F64 (*dp%d)(F64, F64) = dadd;" % step)
                self.emit("%s = dp%d(%s, 1.25);" %
                          (r.choice(self.floats), step, r.choice(self.floats)))
            elif kind == "dclass" and self.floats:
                # a class of two doubles, passed by value
                self.emit("D2 dd%d;" % step)
                self.emit("dd%d.a = %s;" % (step, r.choice(self.floats)))
                self.emit("dd%d.b = %s;" % (step, r.choice(self.floats)))
                self.emit("%s = sumd2(dd%d);" % (r.choice(self.floats), step))
            elif kind == "darray" and self.ints:
                # a double array summed in a loop with an `I64` index
                self.emit("F64 fa%d[4];" % step)
                self.emit("for (I64 fi%d=0; fi%d<4; fi%d=fi%d+1)" %
                          (step, step, step, step))
                self.emit("{")
                self.emit("  fa%d[fi%d] = (F64)((%s + fi%d) & 15);" %
                          (step, step, r.choice(self.ints), step))
                self.emit("}")
                self.emit("F64 dsum%d = 0.0;" % step)
                self.emit("for (I64 fj%d=0; fj%d<4; fj%d=fj%d+1)" %
                          (step, step, step, step))
                self.emit("{")
                self.emit("  dsum%d = dsum%d + fa%d[fj%d];" % (step, step, step, step))
                self.emit("}")
                self.emit("%s = dsum%d;" % (r.choice(self.floats), step))
            elif kind == "castchain" and self.ints:
                # `(I64)(F64)(I64)`, truncated toward zero at every step
                self.emit("%s = ((I64)((F64)(%s & 255) * 1.5)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
            elif kind == "narrowcall" and self.ints:
                # a `U8` return and `U8`/`I16` parameters
                # The arguments are deliberately wider than the parameters, so the
                # callee has to see them truncated the way C truncates them.
                self.emit("%s = (retn(%s) + narrow(%s, %s & 30000)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints),
                           r.choice(self.ints), r.choice(self.ints), MASK32))
            elif kind == "narrowfield" and self.ints:
                # a byte field next to a 64-bit one
                self.emit("N nn%d;" % step)
                self.emit("nn%d.a = %s;" % (step, r.choice(self.ints)))
                self.emit("nn%d.b = (U8)(%s & 255);" % (step, r.choice(self.ints)))
                self.emit("%s = (nn%d.a + (I64)nn%d.b) & %s;" %
                          (r.choice(self.ints), step, step, MASK32))
            elif kind == "fieldptr" and self.classes:
                # a pointer to a class field
                name, fields = self.classes[0]
                self.emit("%s cf%d;" % (name, step))
                self.emit("I64 *fq%d = &cf%d.x;" % (step, step))
                self.emit("*fq%d = %s & %s;" % (step, r.choice(self.ints), MASK32))
                self.emit("cf%d.y = *fq%d + 3;" % (step, step))
                self.emit("%s = (*fq%d + cf%d.y) & %s;" %
                          (r.choice(self.ints), step, step, MASK32))
            elif kind == "strread" and self.ints:
                # a string read through a `U8 *` with an index in a loop
                self.emit("U8 *sp%d = \"abcdef\";" % step)
                self.emit("I64 ss%d = 0;" % step)
                self.emit("for (I64 si%d=0; si%d<6; si%d=si%d+1)" %
                          (step, step, step, step))
                self.emit("{")
                self.emit("  ss%d = ss%d + (I64)sp%d[si%d];" %
                          (step, step, step, step))
                self.emit("}")
                self.emit("%s = (%s + ss%d) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, MASK32))
            elif kind == "switchdefault" and self.ints:
                # a `default` and a case that falls into it
                self.emit("switch ((I64)%s %% 3)" % r.choice(self.ints))
                self.emit("{")
                self.emit("  case 0:")
                self.emit("    %s = %s;" % (r.choice(self.ints), self.expr_int()))
                self.emit("    break;")
                self.emit("  case 1:")
                self.emit("    %s = %s;" % (r.choice(self.ints), self.expr_int()))
                self.emit("  default:")
                self.emit("    %s = (%s + 1) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("    break;")
                self.emit("}")
            elif kind == "nestedbreak" and self.ints:
                # `break` leaving the inner loop only
                a = r.choice(self.ints)
                self.emit("for (I64 nb%d=0; nb%d<3; nb%d=nb%d+1)" %
                          (step, step, step, step))
                self.emit("{")
                self.emit("  for (I64 nc%d=0; nc%d<3; nc%d=nc%d+1)" %
                          (step, step, step, step))
                self.emit("  {")
                self.emit("    if (nc%d == 1)" % step)
                self.emit("    {")
                self.emit("      break;")
                self.emit("    }")
                self.emit("    %s = (%s + nc%d) & %s;" % (a, a, step, MASK32))
                self.emit("  }")
                self.emit("}")
            elif kind == "classarrayptr" and self.classes:
                # an array of classes written through a pointer
                name, fields = self.classes[0]
                self.emit("%s ca%d[3];" % (name, step))
                self.emit("%s *cap%d = ca%d;" % (name, step, step))
                self.emit("for (I64 ci%d=0; ci%d<3; ci%d=ci%d+1)" %
                          (step, step, step, step))
                self.emit("{")
                self.emit("  cap%d[ci%d].x = (I64)ci%d + %s;" %
                          (step, step, step, r.choice(self.ints)))
                self.emit("  cap%d[ci%d].y = cap%d[ci%d].x * 2;" %
                          (step, step, step, step))
                self.emit("}")
                self.emit("%s = (ca%d[0].x + ca%d[2].y) & %s;" %
                          (r.choice(self.ints), step, step, MASK32))
            elif kind == "classfptr":
                # a function pointer held in a class field and called through it
                self.emit("H fh%d;" % step)
                self.emit("fh%d.fp = Twice;" % step)
                self.emit("fh%d.tag = %d;" % (step, r.randrange(0, 50)))
                self.emit("%s = (fh%d.fp(%s) + fh%d.tag) & %s;" %
                          (r.choice(self.ints), step, r.randrange(0, 40), step, MASK32))
            elif kind == "floatmix" and self.floats:
                # `F64` arithmetic with several operators, kept in a bounded range
                f = r.choice(self.floats)
                self.emit("%s = (%s + 1.5) * 2.0 - 0.5 / 1.25;" % (f, f))
                self.emit("if (%s > 1000.0)" % f)
                self.emit("{")
                self.emit("  %s = %s - 1000.0;" % (f, f))
                self.emit("}")
                if self.ints:
                    self.emit("%s = %s + (F64)(%s & 15);" %
                              (r.choice(self.floats), f, r.choice(self.ints)))
            elif kind == "conv" and self.floats and self.ints:
                # An argument whose type is not the parameter's: C converts it at
                # the call, so a double handed to an `I64` parameter arrives
                # truncated and an integer handed to an `F64` parameter arrives as
                # a double. A backend that places the argument by its own type
                # reads a register nobody wrote.
                f = r.choice(self.floats)
                a = r.choice(self.ints)
                pick = r.randrange(0, 3)
                if pick == 0:
                    self.emit("%s = (fi(%s, %d) + fi(%d, %s)) & %s;" %
                              (a, f, r.randrange(0, 90), r.randrange(0, 90), f,
                               MASK32))
                elif pick == 1:
                    self.emit("%s = ff(%d, %s);" %
                              (r.choice(self.floats), r.randrange(0, 20), a))
                else:
                    self.emit("%s = (I64)ff(%s, %d) & %s;" %
                              (a, f, r.randrange(0, 40), MASK32))
            elif kind == "recursion":
                self.emit("%s = rec(%s & 5);" % (r.choice(self.ints),
                                                 self.expr_int()))
            elif kind == "fptr":
                self.emit("I64 (*fp%d)(I64, F64) = fi;" % step)
                self.emit("%s = fp%d(%s, %s.5) & %s;" %
                          (r.choice(self.ints), step, self.expr_int(),
                           r.randrange(0, 20), MASK32))
            elif kind == "classwitharray":
                self.emit("Q qa%d[2];" % step)
                self.emit("qa%d[0].qn=%d;" % (step, r.randrange(0, 90)))
                self.emit("qa%d[0].qb[0]=%d;" % (step, r.randrange(0, 90)))
                self.emit("qa%d[0].qb[1]=%d;" % (step, r.randrange(0, 90)))
                self.emit("qa%d[0].qb[2]=%d;" % (step, r.randrange(0, 90)))
                self.emit("qa%d[1]=qa%d[0];" % (step, step))
                self.emit("qa%d[0].qb[2]=%d;" % (step, r.randrange(0, 90)))
                self.emit("%s = (%s + qa%d[1].qn + qa%d[1].qb[0]*2 + qa%d[1].qb[2]*3) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, step, MASK32))
            elif kind == "classresultarg":
                # `tw(mw(v))`: the result of one call handed straight to the next.
                # Twelve bytes come back in two registers, and passing only the first
                # left the callee reading the second out of whatever was left in it.
                self.emit("W wv%d = mw(%s & 63);" % (step, self.expr_int()))
                self.emit("%s = (%s + tw(wv%d) + tw(mw(%s & 31))) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step,
                           self.expr_int(), MASK32))
            elif kind == "smallclass":
                # Three bytes copied into a three-byte element, then through a
                # pointer. A whole-word store writes five bytes past the element and
                # the neighbouring fields read back wrong, with no error anywhere.
                self.emit("S sm%d[3];" % step)
                for e in range(3):
                    self.emit("sm%d[%d].pa=%d;" % (step, e, e + 1))
                    self.emit("sm%d[%d].pb=%d;" % (step, e, e + 4))
                    self.emit("sm%d[%d].pc=%d;" % (step, e, e + 7))
                self.emit("sm%d[1]=sm%d[2];" % (step, step))
                self.emit("S *sp%d = &sm%d[0];" % (step, step))
                self.emit("*sp%d=sm%d[1];" % (step, step))
                self.emit("%s = (%s + sm%d[0].pa*100 + sm%d[1].pb*10 + sm%d[2].pc) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, step, MASK32))
            elif kind == "fptrtable":
                # A table of function addresses, filled at declaration and called
                # through an index: the address is data, and the call is indirect.
                # `I64 vect[4]={&IntMy40,...}` is how the mirror builds an interrupt
                # vector table, so this is the shape that keeps it honest.
                self.emit("I64 (*ft%d[2])(I64, F64) = {fi, fj};" % step)
                self.emit("I64 k%d = %s & 1;" % (step, self.expr_int()))
                self.emit("%s = ft%d[k%d](%s, %s.5) & %s;" %
                          (r.choice(self.ints), step, step, self.expr_int(),
                           r.randrange(0, 20), MASK32))
            elif kind == "mixclass" and self.classes and self.floats:
                # A class with two integers and a double field, passed by value: the
                # double travels in a vector register and the integers in two integer
                # ones, so a backend that places the fields by their own type or all of
                # them in integers reads the wrong register.
                name, fields = self.classes[0]
                self.emit("%s mx%d;" % (name, step))
                self.emit("mx%d.x = %s & 63;" % (step, r.choice(self.ints)))
                self.emit("mx%d.y = %d;" % (step, r.randrange(0, 40)))
                self.emit("mx%d.w = %s;" % (step, r.choice(self.floats)))
                self.emit("%s = (%s + fc0(mx%d)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, MASK32))
                self.emit("mx%d.w = mx%d.w * 2.0;" % (step, step))
                self.emit("%s = (%s + fc0(mx%d) + (I64)mx%d.w) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "callindex" and self.classes:
                # A class-returning call used as an index: the class comes back in
                # registers and its field is the subscript.
                self.emit("I64 cx%d[4] = {7, 8, 9, 10};" % step)
                self.emit("%s = (%s + cx%d[mkC0(%s & 3, 0).x]) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step,
                           r.choice(self.ints), MASK32))
                self.emit("%s = (%s + cx%d[mkC0(mkC0(%s & 3, 0).x & 3, 0).x]) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step,
                           r.choice(self.ints), MASK32))
            elif kind == "swcallptr" and self.classes:
                # A switch on a class field of an element a call returned a pointer to.
                self.emit("gca[0].x = 0;")
                self.emit("gca[1].x = 1;")
                self.emit("switch (rowp(%s & 1)->x)" % r.choice(self.ints))
                self.emit("{")
                self.emit("  case 0:")
                self.emit("    %s = (%s + 13) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("    break;")
                self.emit("  case 1:")
                self.emit("    %s = (%s + rowp(1)->y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("    break;")
                self.emit("  default:")
                self.emit("    %s = (%s + 1) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("    break;")
                self.emit("}")
            elif kind == "callinprint":
                # A call inside an array index inside a print argument: the print holds
                # the format word on the stack while the index runs, which is where a
                # call used to enter with rsp eight bytes off sixteen.
                self.emit("I64 ci%d[4] = {11, 22, 33, 44};" % step)
                self.emit('"%%ld\\n", ci%d[rec(%s & 3) & 3];' % (step, r.choice(self.ints)))
            elif kind == "assignarg" and self.classes:
                # A class assignment used as a call argument: the assigned class is the
                # value, and it has to reach the callee in the registers a class of that
                # size travels in.
                name, fields = self.classes[0]
                self.emit("%s ag%d;" % (name, step))
                self.emit("%s = (%s + fc0(ag%d = mk%s(%s & 15, %d))) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, name,
                           r.choice(self.ints), r.randrange(0, 20), MASK32))
                self.emit("%s = (%s + ag%d.x + ag%d.y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "compound" and self.classes:
                # Compound assignment and increment on class fields, and a class field
                # used as the loop variable of a `for`.
                name, fields = self.classes[0]
                self.emit("%s cp%d;" % (name, step))
                self.emit("cp%d.x = %s & 63;" % (step, r.choice(self.ints)))
                self.emit("cp%d.y = %d;" % (step, r.randrange(1, 30)))
                self.emit("cp%d.x += 5;" % step)
                self.emit("cp%d.x -= 2;" % step)
                self.emit("cp%d.x *= 3;" % step)
                self.emit("cp%d.x /= 4;" % step)
                self.emit("cp%d.x %%= 7;" % step)
                self.emit("cp%d.y <<= 2;" % step)
                self.emit("cp%d.y ^= 3;" % step)
                self.emit("cp%d.x++;" % step)
                self.emit("--cp%d.y;" % step)
                self.emit("%s = (%s + cp%d.x + cp%d.y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("%s cc%d;" % (name, step))
                self.emit("I64 cl%d = 0;" % step)
                self.emit("for (cc%d.x = 0; cc%d.x < 3; cc%d.x = cc%d.x + 1) cl%d = cl%d + 1;" %
                          (step, step, step, step, step, step))
                self.emit("%s = (%s + cl%d + cc%d.x) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "unionnest":
                # A union inside a class, and an array of unions inside another class.
                self.emit("CU uc%d;" % step)
                self.emit("uc%d.u.i = %s & 63;" % (step, r.choice(self.ints)))
                self.emit("uc%d.tag = %d;" % (step, r.randrange(0, 40)))
                self.emit("CA ua%d;" % step)
                self.emit("ua%d.arr[0].i = uc%d.u.i + 1;" % (step, step))
                self.emit("ua%d.arr[1].f = %s;" % (step, r.choice(self.floats)))
                self.emit("%s = (%s + uc%d.u.i + uc%d.tag + ua%d.arr[0].i + (I64)(ua%d.arr[1].f)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, step, step, MASK32))
            elif kind == "bitops" and self.classes:
                # Bitwise operators on class fields, then a short-circuit condition
                # built from them.
                name, fields = self.classes[0]
                self.emit("%s bo%d;" % (name, step))
                self.emit("bo%d.x = (%s & 65535) | 15;" % (step, r.choice(self.ints)))
                self.emit("bo%d.y = bo%d.x ^ 255;" % (step, step))
                self.emit("%s = (%s + (bo%d.x & 255) + (bo%d.y >> 4) + (~bo%d.y & 15)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, step, MASK32))
                self.emit("if (bo%d.x > 0 && bo%d.y < 100000)" % (step, step))
                self.emit("{")
                self.emit("  %s = (%s + 3) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("}")
            elif kind == "arrayptr" and self.classes:
                # A pointer to an array of classes: the stride of one step is the size
                # of a row, not the size of an element.
                name, fields = self.classes[0]
                self.emit("%s aa%d[2][2];" % (name, step))
                self.emit("%s (*ap%d)[2] = aa%d;" % (name, step, step))
                self.emit("ap%d[1][1].x = %s & 63;" % (step, r.choice(self.ints)))
                self.emit("ap%d[0][1].y = %d;" % (step, r.randrange(0, 40)))
                self.emit("%s = (%s + aa%d[1][1].x + aa%d[0][1].y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("%s = (%s + (I64)((U8 *)&ap%d[1] - (U8 *)&ap%d[0])) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "callidx" and self.classes:
                # A class array indexed by a value that comes back from a call.
                name, fields = self.classes[0]
                self.emit("%s cb%d[2];" % (name, step))
                self.emit("cb%d[0].x = %d;" % (step, r.randrange(0, 30)))
                self.emit("cb%d[1].x = %d;" % (step, r.randrange(0, 30)))
                self.emit("%s = (%s + cb%d[narrow((U8)%s, (I16)%s) & 1].x) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step,
                           r.choice(self.ints), r.choice(self.ints), MASK32))
            elif kind == "sdivfield" and self.classes:
                # Signed division and remainder of class fields, with negative operands:
                # the remainder takes the sign of the dividend, which an unsigned or a
                # truncating divide gets wrong.
                name, fields = self.classes[0]
                self.emit("%s sd%d;" % (name, step))
                self.emit("sd%d.x = 0 - (I64)(%s & 63);" % (step, r.choice(self.ints)))
                self.emit("sd%d.y = sd%d.x * 3 - 7;" % (step, step))
                self.emit("%s = (%s + sd%d.x / 7 + sd%d.x %% 7 + sd%d.y / 5 + sd%d.y %% 5) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, step, step, MASK32))
            elif kind == "callmember" and self.classes:
                # A class-returning call whose result is read as a member inside another
                # call's argument list.
                self.emit("%s = (%s + narrow((U8)mkC0(%s & 15, %d).x, (I16)mkC0(%s & 15, %d).y)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints),
                           r.choice(self.ints), r.randrange(0, 20),
                           r.choice(self.ints), r.randrange(0, 20), MASK32))
            elif kind == "globalclass" and self.classes:
                # A global class instance and a global array of classes.
                self.emit("gc.x = %s & 63;" % r.choice(self.ints))
                self.emit("gc.y = %d;" % r.randrange(0, 40))
                self.emit("gca[1].x = %s & 31;" % r.choice(self.ints))
                self.emit("%s = (%s + gc.x + gc.y + gca[1].x) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("gca[0].y = gc.x + 1;")
                self.emit("%s = (%s + gca[0].y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
            elif kind == "globalfloat":
                # A global double array, read and written.
                self.emit("gfarr[%d] = %s;" % (r.randrange(0, 3), r.choice(self.floats)))
                self.emit("gfarr[0] = gfarr[0] + 1.5;")
                self.emit("%s = (%s + (I64)(gfarr[0] * 2.0)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
            elif kind == "narrowsigned":
                # Narrow signed class fields, stored negative and read back extended.
                self.emit("NS ns%d;" % step)
                self.emit("ns%d.na = 0 - (I8)(%s & 63);" % (step, r.choice(self.ints)))
                self.emit("ns%d.nb = 0 - (I16)(%s & 511);" % (step, r.choice(self.ints)))
                self.emit("ns%d.nc = 0 - (I32)(%s & 1023);" % (step, r.choice(self.ints)))
                self.emit("%s = (%s + ns%d.na + ns%d.nb + ns%d.nc) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, step, MASK32))
                self.emit("ns%d.na = ns%d.na + 1;" % (step, step))
                self.emit("ns%d.nb = ns%d.nb * 2;" % (step, step))
                self.emit("%s = (%s + ns%d.na + ns%d.nb) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "unionmix":
                # The same eight bytes as a double, as an integer and as a byte.
                self.emit("union UV um%d;" % step)
                self.emit("um%d.f = %s;" % (step, r.choice(self.floats)))
                self.emit("%s = (%s + (I64)(um%d.f * 4.0)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, MASK32))
                self.emit("um%d.i = (I64)(um%d.f * 8.0);" % (step, step))
                self.emit("%s = (%s + (I64)(um%d.f * 4.0) + um%d.i) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("um%d.b[3] = 65;" % step)
                self.emit("%s = (%s + (I64)um%d.b[3]) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, MASK32))
            elif kind == "swcall" and self.classes:
                # A class-returning call as the `switch` value.
                self.emit("switch (mkC0(%s & 3, 0).x)" % r.choice(self.ints))
                self.emit("{")
                self.emit("  case 0:")
                self.emit("    %s = (%s + 5) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("    break;")
                self.emit("  case 1:")
                self.emit("    %s = (%s + 7) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("    break;")
                self.emit("  default:")
                self.emit("    %s = (%s + 9) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("    break;")
                self.emit("}")
            elif kind == "loopclass" and self.classes:
                # A class local declared inside a loop body, rebuilt each pass.
                name, fields = self.classes[0]
                self.emit("for (I64 lc%d = 0; lc%d < 3; lc%d = lc%d + 1)" %
                          (step, step, step, step))
                self.emit("{")
                self.emit("  %s lt%d;" % (name, step))
                self.emit("  lt%d.x = lc%d + %s;" % (step, step, r.choice(self.ints)))
                self.emit("  lt%d.y = lt%d.x * 2;" % (step, step))
                self.emit("  %s = (%s + lt%d.x + lt%d.y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("}")
            elif kind == "tern3" and self.classes:
                # Three-deep conditionals between class values.
                name, fields = self.classes[0]
                self.emit("%s ta%d = mk%s(%s & 15, 1);" % (name, step, name, r.choice(self.ints)))
                self.emit("%s tb%d = mk%s(%s & 15, 2);" % (name, step, name, r.choice(self.ints)))
                self.emit("%s tc%d = mk%s(%s & 15, 3);" % (name, step, name, r.choice(self.ints)))
                self.emit("%s td%d = (ta%d.x > tb%d.x) ? ((tb%d.x > tc%d.x) ? tb%d : tc%d) : ((ta%d.x > tc%d.x) ? ta%d : tc%d);" %
                          (name, step, step, step, step, step, step, step, step, step, step, step))
                self.emit("%s = (%s + td%d.x + td%d.y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "twoclass" and self.classes:
                # Two class arguments, the callee mutating its copy of the first.
                self.emit("%s tw%d = mk%s(%s & 15, %d);" %
                          (self.classes[0][0], step, self.classes[0][0],
                           r.choice(self.ints), r.randrange(0, 20)))
                self.emit("%s = (%s + twoc(tw%d, tw%d)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("%s = (%s + tw%d.x) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, MASK32))
            elif kind == "fprint" and self.floats:
                # `%f` through a variadic call: the caller has to say how many vector
                # registers it used, and a backend that leaves that count alone prints
                # a stale register or nothing.
                self.emit('printf("%%f %%f\\n", %s, %s * 2.0);' %
                          (r.choice(self.floats), r.choice(self.floats)))
            elif kind == "argspill" and self.classes:
                # A class argument that straddles the register and stack boundary.
                self.emit("%s = (%s + spill6(%s & 15, %s & 15, %d, %d, %d, mkC0(%s & 15, %d), %d)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints),
                           r.choice(self.ints), r.choice(self.ints),
                           r.randrange(0, 20), r.randrange(0, 20), r.randrange(0, 20),
                           r.choice(self.ints), r.randrange(0, 20),
                           r.randrange(0, 20), MASK32))
            elif kind == "ptrassign" and self.classes:
                # A class value copied through pointers and between array elements: the
                # copy must take the whole class and must not alias its source.
                name, fields = self.classes[0]
                self.emit("%s pc%d[2];" % (name, step))
                self.emit("%s *pca%d = &pc%d[0];" % (name, step, step))
                self.emit("%s *pcb%d = &pc%d[1];" % (name, step, step))
                self.emit("*pca%d = mk%s(%s & 63, %d);" %
                          (step, name, r.choice(self.ints), r.randrange(0, 40)))
                self.emit("*pcb%d = *pca%d;" % (step, step))
                self.emit("pc%d[0].x = %d;" % (step, r.randrange(0, 30)))
                self.emit("%s = (%s + pc%d[1].x + pc%d[1].y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("pc%d[0] = pc%d[1];" % (step, step))
                self.emit("%s = (%s + pc%d[0].x) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, MASK32))
            elif kind == "reclass" and self.classes:
                # A class returned from a recursive call.
                self.emit("C0 rr%d = rstep(mkC0(%s & 31, %d), %d);" %
                          (step, r.choice(self.ints), r.randrange(0, 20),
                           r.randrange(0, 8)))
                self.emit("%s = (%s + rr%d.x + rr%d.y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "ptrdiff" and self.classes:
                # Class pointer arithmetic: the stride is the class size, a difference
                # of two class pointers counts elements, and the byte view of the same
                # step is the size. A backend that scaled by one gets both wrong.
                name, fields = self.classes[0]
                self.emit("%s pa%d[3];" % (name, step))
                self.emit("%s *pap%d = pa%d;" % (name, step, step))
                self.emit("(pap%d + 2)->x = %s & 63;" % (step, r.choice(self.ints)))
                self.emit("pap%d[1].y = %d;" % (step, r.randrange(0, 40)))
                self.emit("%s = (%s + pa%d[2].x + pa%d[1].y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("%s = (%s + (I64)((pap%d + 2) - pap%d)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("%s = (%s + (I64)((U8 *)(pap%d + 1) - (U8 *)pap%d)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "shfield" and self.classes:
                # Shifts and an unsigned comparison of class fields: the same bits read
                # as signed and as unsigned answer differently.
                name, fields = self.classes[0]
                self.emit("%s sv%d;" % (name, step))
                self.emit("sv%d.x = %s & 63;" % (step, r.choice(self.ints)))
                self.emit("sv%d.y = (I64)((U64)sv%d.x << 33);" % (step, step))
                self.emit("%s = (%s + (I64)((U64)sv%d.y >> 5) + (sv%d.y >> 5)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("if ((U64)sv%d.y > 10)" % step)
                self.emit("{")
                self.emit("  %s = (%s + 1) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("}")
            elif kind == "udivfield" and self.classes:
                # Unsigned division and remainder of a class field: a signed divide
                # answers a different number for any value with the high bit set.
                name, fields = self.classes[0]
                self.emit("%s uv%d;" % (name, step))
                self.emit("uv%d.x = %s & 63;" % (step, r.choice(self.ints)))
                self.emit("uv%d.y = (I64)((U64)uv%d.x * 1000000007);" % (step, step))
                self.emit("%s = (%s + (I64)((U64)uv%d.y / 7) + (I64)((U64)uv%d.y %% 7)) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "swfield" and self.classes:
                # A `switch` on a field of a class array element reached through two
                # levels of pointer: the switch value has to come back through both.
                name, fields = self.classes[0]
                self.emit("%s sf%d[3];" % (name, step))
                for e in range(3):
                    self.emit("sf%d[%d]=mk%s(%d,%d);" % (step, e, name, e, e + 1))
                self.emit("%s *sfp%d = sf%d;" % (name, step, step))
                self.emit("%s **sfq%d = &sfp%d;" % (name, step, step))
                self.emit("switch ((*sfq%d)[%s & 1].x)" % (step, r.choice(self.ints)))
                self.emit("{")
                self.emit("  case 0:")
                self.emit("    %s = (%s + 11) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("    break;")
                self.emit("  case 1:")
                self.emit("    %s = (%s + (*sfq%d)[2].y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, MASK32))
                self.emit("    break;")
                self.emit("  default:")
                self.emit("    %s = (%s + 1) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), MASK32))
                self.emit("    break;")
                self.emit("}")
            elif kind == "fpclassret" and self.classes:
                # A class value returned through a function-pointer array element: the
                # address is data, and the twenty-four-byte result comes back through
                # the memory path while the call itself is indirect.
                name, fields = self.classes[0]
                self.emit("%s (*fpc%d[2])(I64, I64) = {mk%s, mk%s};" %
                          (name, step, name, name))
                self.emit("I64 kk%d = %s & 1;" % (step, self.expr_int()))
                self.emit("%s = (%s + fpc%d[kk%d](%s & 63, %d).x + fpc%d[kk%d](%s & 63, %d).y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step,
                           r.choice(self.ints), r.randrange(0, 40), step, step,
                           r.choice(self.ints), r.randrange(0, 40), MASK32))
            elif kind == "deepwalk" and self.classes:
                # Two levels of class pointer: `(*q)->x` and `(**q).y` are the same
                # field reached two ways, and a walk that loads the wrong level reads
                # the class header instead of the field.
                name, fields = self.classes[0]
                self.emit("%s dw%d;" % (name, step))
                self.emit("dw%d.x = %s & 63;" % (step, r.choice(self.ints)))
                self.emit("dw%d.y = %d;" % (step, r.randrange(0, 40)))
                self.emit("%s *dwp%d = &dw%d;" % (name, step, step))
                self.emit("%s **dwq%d = &dwp%d;" % (name, step, step))
                self.emit("%s = (%s + (*dwq%d)->x + (**dwq%d).y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("(**dwq%d).x = (*dwq%d)->y + 1;" % (step, step))
                self.emit("%s = (%s + dw%d.x) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, MASK32))
            elif kind == "derefarg" and self.classes:
                # `*(p+1)` on a class pointer is a class lvalue, and it takes the same
                # two registers a name does. Passing one word left the callee reading
                # its second field out of whatever was left in the register.
                name, fields = self.classes[0]
                self.emit("%s dv%d[3];" % (name, step))
                for e in range(3):
                    self.emit("dv%d[%d]=mk%s(%d,%d);" % (step, e, name, e + 1, e + 2))
                self.emit("%s *dpv%d = dv%d;" % (name, step, step))
                self.emit("%s = (%s + fc0(*(dpv%d + 1)) + (*(dpv%d + 2)).x) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "rowptr" and self.classes:
                # A row of a two-dimensional class array is its own address: loading
                # the first field as a pointer read through it.
                name, fields = self.classes[0]
                self.emit("%s rv%d[2][2];" % (name, step))
                self.emit("for (I64 ri%d=0; ri%d<2; ri%d=ri%d+1)" %
                          (step, step, step, step))
                self.emit("{")
                self.emit("  for (I64 rj%d=0; rj%d<2; rj%d=rj%d+1)" %
                          (step, step, step, step))
                self.emit("  {")
                self.emit("    rv%d[ri%d][rj%d]=mk%s(ri%d*2+rj%d, ri%d+rj%d);" %
                          (step, step, step, name, step, step, step, step))
                self.emit("  }")
                self.emit("}")
                self.emit("%s *rr%d = rv%d[1];" % (name, step, step))
                self.emit("%s = (%s + rr%d[1].x + rv%d[0][1].y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "classternary" and self.classes:
                # A conditional that yields a class: both words have to arrive, and a
                # field read of it needs the value spilled. Loading one word answered
                # with the first field and left the second to whatever was in rdx.
                name, fields = self.classes[0]
                self.emit("I64 ctc%d = %s & 1;" % (step, r.choice(self.ints)))
                self.emit("%s ctt%d = ctc%d ? mk%s(%s, %s) : mk%s(%s, %s);" %
                          (name, step, step, name, self.expr_int(), self.expr_int(),
                           name, self.expr_int(), self.expr_int()))
                self.emit("%s = (%s + ctt%d.x + ctt%d.y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("%s = (%s + (ctc%d ? mk%s(3, 4) : mk%s(5, 6)).y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, name, name,
                           MASK32))
            elif kind == "classchain" and self.classes:
                # `c = d = e = mk(...)`: each step's own value is the class, so the
                # chain copies it on. Leaving the address of the copy's temporary in
                # rax gave the next target that address's bytes.
                name, fields = self.classes[0]
                self.emit("%s cc%d;" % (name, step))
                self.emit("%s cd%d;" % (name, step))
                self.emit("%s ce%d;" % (name, step))
                self.emit("cc%d = cd%d = ce%d = mk%s(%s, %s);" %
                          (step, step, step, name, self.expr_int(), self.expr_int()))
                self.emit("%s = (%s + cc%d.x + cd%d.y + ce%d.x) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, step,
                           MASK32))
            elif kind == "classarray" and self.classes:
                name, fields = self.classes[0]
                self.emit("%s ca%d[2];" % (name, step))
                self.emit("ca%d[0]=mk%s(%s,%s);" % (step, name, self.expr_int(),
                                                   self.expr_int()))
                self.emit("ca%d[1]=mk%s(%s,%s);" % (step, name, self.expr_int(),
                                                   self.expr_int()))
                self.emit("%s = ca%d[0].x + ca%d[1].y;" %
                          (r.choice(self.ints), step, step))
            elif kind == "initcall" and self.classes:
                # A brace initialiser whose values are calls: an array of classes from
                # calls, a class local whose fields come from calls, and an array only
                # partly filled, where C zeroes the rest and the frame slot otherwise
                # holds what was there before.
                name, fields = self.classes[0]
                self.emit("%s ica%d[2] = {mk%s(%s, %s), mk%s(%s, %s)};" %
                          (name, step, name, self.expr_int(), self.expr_int(),
                           name, self.expr_int(), self.expr_int()))
                self.emit("%s icq%d = {%s, %s};" %
                          (name, step, self.expr_int(), self.expr_int()))
                self.emit("%s icp%d[2] = {mk%s(%s, %s)};" %
                          (name, step, name, self.expr_int(), self.expr_int()))
                self.emit("%s = (%s + ica%d[0].x + ica%d[1].y + icq%d.x + icq%d.y"
                          " + icp%d[0].x + icp%d[1].y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, step,
                           step, step, step, MASK32))
            elif kind == "fieldcall" and self.classes:
                # A field assigned inside a while condition, and a compound assignment on
                # a field through a call: both hold a value on the stack while a call runs,
                # which is where the alignment fault family lives.
                name, fields = self.classes[0]
                self.emit("%s fcv%d[2];" % (name, step))
                self.emit("fcv%d[0]=mk%s(%s,%s);" % (step, name, self.expr_int(),
                                                    self.expr_int()))
                self.emit("fcv%d[1]=mk%s(%s,%s);" % (step, name, self.expr_int(),
                                                    self.expr_int()))
                self.emit("fcv%d[0].x = fcv%d[0].x %% 20;" % (step, step))
                self.emit("fcv%d[1].x = fcv%d[1].x %% 20;" % (step, step))
                self.emit("I64 fcw%d = 0;" % step)
                self.emit("while ((fcv%d[fcw%d].x = fcv%d[fcw%d].x + 1) < 20)" %
                          (step, step, step, step))
                self.emit("{")
                self.emit("  fcv%d[fcw%d].y += mk%s(%s,%s).x;" %
                          (step, step, name, self.expr_int(), self.expr_int()))
                self.emit("  fcw%d = 1 - fcw%d;" % (step, step))
                self.emit("}")
                self.emit("%s = (%s + fcv%d[0].x + fcv%d[1].y + fcw%d) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, step,
                           MASK32))
            elif kind == "ternclassarg" and self.classes:
                # A class value from a conditional whose branches are calls, handed to a
                # function that takes a class, and a compound assignment on a field reached
                # through an array index that is itself a call.
                name, fields = self.classes[0]
                self.emit("%s tcv%d[2];" % (name, step))
                self.emit("tcv%d[0]=mk%s(%s,%s);" % (step, name, self.expr_int(),
                                                    self.expr_int()))
                self.emit("tcv%d[1]=mk%s(%s,%s);" % (step, name, self.expr_int(),
                                                    self.expr_int()))
                self.emit("%s = (%s + fc0((%s & 1) ? mk%s(%s,%s) : mk%s(%s,%s))) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), self.expr_int(),
                           name, self.expr_int(), self.expr_int(),
                           name, self.expr_int(), self.expr_int(), MASK32))
                self.emit("tcv%d[fc0(mk%s(%s,%s)) & 1].y += fc0(mk%s(%s,%s));" %
                          (step, name, self.expr_int(), self.expr_int(),
                           name, self.expr_int(), self.expr_int()))
                self.emit("%s = (%s + tcv%d[0].x + tcv%d[1].y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
            elif kind == "looptclass" and self.classes:
                # A class local started from calls in a `for` initialiser, a `do`/`while`
                # condition that assigns a field through a call, and a call in the loop's
                # own increment: three places where a value is live across a call.
                name, fields = self.classes[0]
                self.emit("I64 lti%d = 0;" % step)
                self.emit("for (%s ltv%d = {%s, %s}; lti%d < 3; lti%d = lti%d + 1)" %
                          (name, step, self.expr_int(), self.expr_int(), step, step, step))
                self.emit("{")
                self.emit("  ltv%d.x = ltv%d.x + fc0(mk%s(%s, %s));" %
                          (step, step, name, self.expr_int(), self.expr_int()))
                self.emit("  do")
                self.emit("  {")
                self.emit("    ltv%d.y = ltv%d.y + 1;" % (step, step))
                self.emit("  } while ((ltv%d.y = ltv%d.y + fc0(mk%s(1, %s))) < 3);" %
                          (step, step, name, self.expr_int()))
                # The class local lives in the `for` initialiser, so its fields are
                # folded in inside the loop, not after it.
                self.emit("  %s = (%s + ltv%d.x + ltv%d.y) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, step, MASK32))
                self.emit("}")
                self.emit("%s = (%s + lti%d) & %s;" %
                          (r.choice(self.ints), r.choice(self.ints), step, MASK32))
            elif kind == "deepnest":
                a = "dn%d" % step
                self.emit("I64 %s = 0;" % a)
                self.emit("for (I64 %s=0; %s<3; %s=%s+1)" % (a, a, a, a))
                self.emit("{")
                self.emit("  if (%s == 1)" % a)
                self.emit("  {")
                self.emit("    for (I64 b%d=0; b%d<2; b%d=b%d+1)" % (step, step, step, step))
                self.emit("    {")
                self.emit("      %s = (%s + b%d) & %s;" % (r.choice(self.ints),
                                                           r.choice(self.ints), step, MASK32))
                self.emit("    }")
                self.emit("  }")
                self.emit("  else")
                self.emit("  {")
                self.emit("    %s = %s + 1;" % (r.choice(self.ints), a))
                self.emit("  }")
                self.emit("}")
        # Print the values as well as folding them into the exit code. An exit code
        # is one number out of a whole program: two builds can agree on it while
        # disagreeing about everything on the way there, which is exactly the kind
        # of silent wrong answer this tool exists to find.
        for v in self.ints:
            self.emit('"%%d\\n", (I64)%s;' % v)
        for v in self.floats:
            self.emit('"%%f\\n", (F64)%s;' % v)
        # fold everything into one answer, kept in 0..127 so it is an exit code
        parts = ["(%s & 63)" % v for v in self.ints]
        if self.floats:
            parts.append("((I64)(%s) & 63)" % self.floats[0])
        self.emit("I64 total = %s;" % " + ".join(parts))
        self.emit("return total & 127;")
        self.emit("}")
        return "\n".join(self.lines)


def wrap_c(body):
    import re
    head = ["typedef long I64;", "typedef unsigned char U8;",
            "typedef unsigned short U16;", "typedef unsigned int U32;",
            "typedef unsigned long U64;", "typedef double F64;",
            "typedef signed char I8;", "typedef short I16;",
            "typedef int I32;"]
    # HolyC's `class Name { ... };` is C's `typedef struct { ... } Name;`
    body = re.sub(r"class (\w+)\s*\n\s*\{\n(.*?)\n\s*\};",
                  lambda m: "typedef struct\n{\n%s\n} %s;" % (m.group(2), m.group(1)),
                  body, flags=re.S)
    # A HolyC print statement is C's `printf` with the same arguments, so each
    # generated print line becomes the C twin of itself. The integers are `long`
    # on the C side, and C's `%d` reads a 32-bit `int`: HolyC's `%d` is 64-bit
    # (TempleOS `Kernel/StrPrint.HC`), so the twin's format is widened to `%ld`
    # the way the compiler widens the HolyC side. Without this the twin printed
    # the low half of the value and the two sides disagreed on nothing real.
    def widen(fmt):
        out = []
        i = 0
        while i < len(fmt):
            if fmt[i] == '%' and i + 1 < len(fmt) and fmt[i + 1] == '%':
                out.append('%%')
                i += 2
            elif fmt[i] == '%' and i + 1 < len(fmt) and fmt[i + 1] in 'duxX':
                out.append('%l' + fmt[i + 1])
                i += 2
            else:
                out.append(fmt[i])
                i += 1
        return ''.join(out)
    body = re.sub(r'^(\s*)"([^"]*)",\s*(.+);\s*$',
                  lambda m: '%sprintf("%s", %s);' % (m.group(1), widen(m.group(2)), m.group(3)),
                  body, flags=re.M)
    return "\n".join(head) + "\n" + body.replace("I64 main()", "int main()") + "\n"


def run(cmd):
    return subprocess.run(cmd, shell=True, capture_output=True, text=True)


def one(seed, keep):
    rng = random.Random(seed)
    g = Gen(rng)
    body = g.build()
    holyc = body
    c = wrap_c(body)
    d = OUT
    open(d + "/p.HC", "w").write(holyc)
    open(d + "/p.c", "w").write(c)
    b = run("%s build %s/p.HC > %s/p.s 2>%s/p.err" % (HOLYC, d, d, d))
    if b.returncode != 0:
        return ("refused", open(d + "/p.err").read().strip().splitlines()[:2])
    l = run("gcc -no-pie -o %s/p.holy %s/p.s 2>%s/link.err" % (d, d, d))
    if l.returncode != 0:
        return ("link", open(d + "/link.err").read().strip().splitlines()[:2])
    l = run("gcc -w -no-pie -o %s/p.c.bin %s/p.c 2>%s/c.err" % (d, d, d))
    if l.returncode != 0:
        return ("crefused", open(d + "/c.err").read().strip().splitlines()[:2])
    h = subprocess.run([d + "/p.holy"], capture_output=True, text=True)
    cc = subprocess.run([d + "/p.c.bin"], capture_output=True, text=True)
    if h.returncode != cc.returncode or h.stdout != cc.stdout:
        if keep:
            open("%s/fail-%d.HC" % (d, seed), "w").write(holyc)
            open("%s/fail-%d.c" % (d, seed), "w").write(c)
        hl = h.stdout.splitlines()
        cl = cc.stdout.splitlines()
        first = next((i for i in range(min(len(hl), len(cl))) if hl[i] != cl[i]),
                     min(len(hl), len(cl)))
        detail = (h.returncode, cc.returncode,
                  cl[first] if first < len(cl) else "<c ends>",
                  hl[first] if first < len(hl) else "<holyc ends>")
        return ("mismatch", detail)
    return ("ok", h.returncode)


def main():
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 50
    base = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    os.makedirs(OUT, exist_ok=True)
    tally = {}
    bad = []
    for i in range(count):
        seed = base + i
        kind, info = one(seed, True)
        tally[kind] = tally.get(kind, 0) + 1
        if kind in ("mismatch", "link"):
            bad.append((seed, kind, info))
    print("programs:", count, "results:", tally)
    for seed, kind, info in bad[:10]:
        print("  seed", seed, kind, info)


if __name__ == "__main__":
    main()
