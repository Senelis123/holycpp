# The stdlib lane

A compiler that compiles `fib.HC` is a demo. A language is a compiler plus the library
a program reaches for on its first real day: a growable array, a string that can be
searched, a hash map, a sort. This lane writes that library in HolyC++ itself, and every
file in it is compiled by this compiler and checked against gcc.

Nothing in `stdlib/` is a binding to C. There is no `malloc` call anywhere, no `strlen`,
no `qsort`. The library is HolyC++ source, so it runs wherever the compiler's output runs
and it proves the language on the way: a hash map written in HolyC++ that agrees with a
C hash map, key by key, is a much stronger statement about the compiler than another
arithmetic probe.

## What is here

| File | What it gives you |
| --- | --- |
| `stdlib/mem.HC` | the arena: `MemInit`, `MemAlloc`, `MemUsed`, `MemLeft`, `MemPeak`, `MemFailures`, `MemMark`, `MemRelease`, `Scratch`/`ScratchBegin`/`ScratchEnd` for a region a pass throws away, and `MemAllocHost`, `MemAllocHostZeroed`, `MemFreeHost` for blocks from the host allocator |
| `stdlib/math.HC` | `MathAbs`, `MathMin`, `MathMax`, `MathClamp`, `MathSign`, `MathGcd`, `MathPow`, `MathIsqrt`, `MathSum` |
| `stdlib/str.HC` | on `U8*`: `StrLen`, `StrCmp`, `StrEq`, `StrCopy`, `StrCat`, `StrFind`, `StrChr`, `StrStartsWith`, `StrToI64`, `I64ToStr`, `StrReverse`, `StrCount`. On `Str` (a string that owns its bytes): `StrInit`, `StrAssign`, `StrAppend`, `StrAppendChar`, `StrText`, `StrSize`, `StrEquals`, `StrIndexOf`, `StrFree` |
| `stdlib/fmt.HC` | numbers written into a buffer the caller owns: `FmtU64`, `FmtI64`, `FmtI64Pad` (zeros, with the sign in front of them) and `FmtI64Align` (spaces, either side) in any base from 2 to 36, `FmtF64` for a float with a fixed number of places, `FmtF64Exp` for the exponent form and `FmtF64G` for printf's `%g`, `FmtF64Shortest` for the shortest round-trip form and `FmtParseF64` to read decimal text back to the nearest double, all rounded the way printf rounds, and `FmtDigits`, `FmtMagnitude`, `FmtDigitsIn`, `FmtReverse` underneath them |
| `stdlib/bigint.HC` | whole numbers wider than a register: `Big` (64 limbs of 32 bits, 2048 bits, a sign and a limb count, one fixed record, nothing allocated), `BigInit`, `BigSetI64`, `BigSetU64`, `BigAdd`, `BigSub`, `BigMul`, `BigCmp`, `BigCmpMag`, `BigToStr`, `BigFromStr`, and `BigTrim`, `BigMagnitude`, `BigAddMag`, `BigSubMag`, `BigDivSmall`, `BigDivMod` (whole division, both ways), `BigShl`, `BigShr`, `BigSetPow2`, `BigBits`, `BigBit`, `BigSetBit` underneath |
| `stdlib/vec.HC` | a growable `I64` array: `VecInit`, `VecReserve`, `VecPush`, `VecGet`, `VecSet`, `VecIn`, `VecPop`, `VecLen`, `VecCap`, `VecData`, `VecClear`, `VecSum`, `VecIndexOf`, `VecFree`, and `PVec`, the same array holding pointers (`PVecInit`, `PVecReserve`, `PVecPush`, `PVecGet`, `PVecSet`, `PVecIn`, `PVecPop`, `PVecLen`, `PVecCap`, `PVecData`, `PVecClear`, `PVecFree`), and `RVec`, the same array holding records inline (`RVecInit`, `RVecReserve`, `RVecPush`, `RVecGet`, `RVecSet`, `RVecIn`, `RVecLen`, `RVecCap`, `RVecSize`, `RVecClear`, `RVecFree`) |
| `stdlib/list.HC` | a linked list and the queue it makes: `ListInit`, `ListPush`, `ListPushFront`, `ListPopFront`, `ListPopBack`, `ListLen`, `ListAt`, `ListIn`, `ListIndexOf`, `ListSum`, `ListReverse`, `ListClear` |
| `stdlib/sort.HC` | `SortInsertion`, `SortQuick`, `Sort`, `SortSorted`, `SortSearch`, `SortCount` |
| `stdlib/map.HC` | a hash map from `I64` to `I64` (`MapInit`, `MapPut`, `MapGet`, `MapHas`, `MapDel`, `MapLen`, `MapCap`, `MapClear`, `MapValueSum`, `MapHash`), and `SMap` with `U8*` keys that are copied into the arena on the way in (`SMapInit`, `SMapPut`, `SMapGet`, `SMapHas`, `SMapDel`, `SMapLen`, `SMapCap`, `SMapClear`, `SMapValueSum`, `SMapKeyBytes`, `SMapHash`), `RMap` for records of a fixed size copied by byte (`RMapInit`, `RMapPut`, `RMapGet`, `RMapHas`, `RMapDel`, `RMapLen`, `RMapCap`, `RMapSize`), and `SMapR`, the two together: string keys, record values (`SMapRInit`, `SMapRPut`, `SMapRGet`, `SMapRHas`, `SMapRDel`, `SMapRLen`, `SMapRCap`, `SMapRSize`) |
| `stdlib/lex.HC` | a tokenizer over `U8*`: `LexInit`, `LexNext`, `LexLexeme`, `LexCount`, `LexKindName`, and the `Token` and `Lexer` classes. Identifiers, keywords, decimal and `0x`, `0o` and `0b` numbers with `_` digit separators, string literals with escapes, character literals of up to eight characters (`$$`, `ab`), float literals with fractions and exponents (`1.5`, `1e18`), the multi-character operators, `//` and `/* */` comments, backslash line continuation, a line counter, and `LexUnescape` for the bytes a string token actually means |
| `stdlib/parse.HC` | a parser for a subset of HolyC over the token stream: `ParseInit`, `ParseProgram`, `ParseCount`, `ParseDump`, and the `ParseNode` and `Parser` classes. Functions, blocks, if/else, while, for, return, declarations, calls, indexing, member access and the C precedence ladder |
| `stdlib/std.HC` | all of the above, in dependency order, behind one include |

A program uses it with one line and one flag:

```sh
holycpp build app.HC --include ../stdlib > app.s
```

```c
#include "std.HC"
```

Every file is guarded with `#ifndef`, so including `std.HC` and one module underneath it
is not a double definition. The tests and examples use a relative include instead
(`#include "../stdlib/std.HC"`), which needs no flag.
`fmt.HC` is the newest file and the smallest: it writes a number into a buffer the caller
already has, with zeros or spaces in front of it and, for a float, a fixed number of places.
The smallest I64 has no positive counterpart, so the magnitude is taken in `U64`
(`FmtMagnitude`), and the sign is written before the padding, which is what makes
`FmtI64Pad(-42, 10, 5)` answer `-0042` and not `00-42`. `tests/test_fmt.HC` checks nineteen
integer answers against numbers worked out by hand, and `c/test_fmt.c` prints the same
nineteen lines with `printf` - `%llx`, `%llo`, `%05lld`, `%5lld`, `%-5lld` and glibc's `%b`
for binary, with base 36 written out in the twin because no `printf` spells it.

`FmtF64` rounds the way printf rounds: to the nearest value, and to the even digit on an
exact half, so 2.5 at no places is `2` and 3.5 is `4`. Its digits are exact rather than the
double's own arithmetic: a double is `mantissa * 2^exponent`, so `mantissa * 10^places`
divided by `2^-exponent` is the scaled value with nothing lost, and the remainder of that
division is the tie-breaker. That is why `bigint.HC` exists - the division is wider than a
register. The first version did the obvious thing and multiplied the fraction by ten for each
digit, which loses the difference exactly where it matters: 0.05 is a double just above the
half, and it answered 0.0 where printf answers 0.1.

`tests/test_fmtfloat.HC` holds fifteen of those cases, and `fmt_sweep.py` widens it: it
writes the same values through `FmtF64` and through `"%.*f"` and diffs the lines.

```
$ ./fmt_sweep.py
1080 of 1080 cases agree with printf

$ ./fmt_sweep.py --values 500 --places 0,1,2,3,4,6,9
3612 of 3612 cases agree with printf
```

The values are a fixed pseudo-random set of 200 (or 500) decimals up to six places plus the
halves that catch a rounding rule out (0.5, 2.5, 3.5, 0.05, 0.15, 2.675, 1.005, 9.995), so a
run answers the same thing every time.

`FmtF64Exp` is the same digits in exponent form - one digit, the point, the places asked for,
`e`, a sign and at least two exponent digits - and `fmt_sweep.py --exponent` checks it against
printf's `"%.*e"` the same way:

```
$ ./fmt_sweep.py --exponent
1080 of 1080 cases agree with printf

$ ./fmt_sweep.py --exponent --values 500 --places 0,1,2,3,6
2580 of 2580 cases agree with printf
```

The scale it multiplies by is chosen, not fixed: the value is `mant * 2^e2`, so asking for
`places` + 20 digits and solving for the power of ten is one multiplication of log10(2), and it
works for a subnormal too, where the mantissa has no implicit leading one. The digits past the
ones printed are truncated rather than rounded, because rounding there as well decides the last
printed digit twice: that is what turned 9.995 into 10.00 when the truncated digits are
9994999... and printf says 9.99.

`fmt_sweep.py --wide` adds the ends of the double range - the smallest subnormal 5e-324, the
largest 1.7976931348623157e308, and the powers of ten between them - and both writers come out
clean:

```
$ ./fmt_sweep.py --wide
1155 of 1155 cases agree with printf

$ ./fmt_sweep.py --wide --exponent
1155 of 1155 cases agree with printf
```

`tests/test_fmtexp.HC` pins ten cases with `c/test_fmtexp.c` as the twin, two of them (1e-30
and 1e30) at the far ends of what the width used to allow.

`FmtF64G` is printf's `%g`: `precision` significant digits, trailing zeros dropped, and the
exponent form once the decimal exponent is below -4 or at least the precision. It shares the
digit routine with the exponent form - `FmtSigDigits` answers `sig` significant digits of a
mantissa and its decimal exponent, and the three writers differ only in how they lay those
digits out. `fmt_sweep.py --general` checks it against `"%.*g"` over precisions 1 to 17:

```
$ ./fmt_sweep.py --general --places 1,2,3,4,5,6
1296 of 1296 cases agree with printf

$ ./fmt_sweep.py --general --places 1,3,6,9,17 --wide
1155 of 1155 cases agree with printf
```

`tests/test_fmtg.HC` pins eleven cases with `c/test_fmtg.c` as the twin: the switch to the
exponent form at the precision, the dropped zeros and the dropped point (`100` and `0`, not
`100.000` and `0.00000`), a negative zero, and the largest double at seventeen digits.

`FmtF64Shortest` is the other half of `%g`: the fewest significant digits that read back as
the same double. The search is over precisions one to seventeen, and the test at each is exact
rather than approximate - the decimal is turned into a whole number in a `Big` and compared
with the value and with half the gap to its neighbour, so there is no epsilon to choose and no
`strtod` to trust. A power of two has half that gap below it, and the test knows.

```
$ ./fmt_sweep.py --shortest
216 of 216 shortest forms agree with repr

$ ./fmt_sweep.py --shortest --wide
231 of 231 shortest forms agree with repr
```

The oracle is Python's `repr`, which is the shortest round-trip form there is a plain check
for; the one difference is that `repr` writes `100.0` where `%g` writes `100`, so the check
drops a trailing `.0` before comparing. The layout follows `%g` with the switch to exponent
form at 16, which is where `repr` switches too. `tests/test_fmtshort.HC` pins thirteen cases
and has no C twin, because `printf` cannot spell the shortest form; `verify.sh` names
`fmt_sweep.py --shortest` as its oracle instead.

`FmtParseF64` reads the other way: decimal text to the nearest double, rounded to even on a
tie. The digits become a `Big`, the value is that `Big` times a power of ten, and placing it on
the double's grid is one division - the quotient carries the mantissa and the remainder decides
the rounding, so nothing is approximated on the way in. The quotient is taken 54 bits wide on
purpose, one more than the mantissa holds, because the bit that falls off is worth one unit
where half a unit is the tie. Below the smallest normal the division is done again in units of
the smallest subnormal, with the numerator shifted rather than the denominator, which is already
as wide as the record holds.

```
$ ./fmt_sweep.py --parse
432 of 432 parsed values agree with float()

$ ./fmt_sweep.py --parse --wide
462 of 462 parsed values agree with float()
```

Each value is written as `repr` and as a fixed-point string with six places, read back, and
written again in its shortest form, so a reader that lands on the wrong double shows up as a
different string rather than as a number that merely looks close. The wide set covers 5e-324 and
1.7976931348623157e308, which is where the subnormal branch and the exponent clamp earn their
keep. `tests/test_fmtparse.HC` pins twelve of those, including a parse that stops at the first
byte that is not part of a number.

`bigint.HC` is a whole number wider than a register: 64 limbs of 32 bits and a sign, one
fixed record with nothing allocated. It was 16 limbs until the float writer needed the whole
range of a double; 2048 bits is about 616 decimal digits, which holds the largest double
written out with twenty places after the point. Addition,
subtraction, multiplication, comparison and decimal text in both directions. The carries are
where the bugs live, so the check is Python: `bignum_check.py` writes one program that adds,
subtracts, multiplies, divides and compares a fixed set of random values up to forty digits,
plus the edges at a limb boundary (2^32-1, 2^32, 2^64-1, 2^64, 10^40 and their negatives), and
diffs every answer against Python's integers, which have no width and cannot carry wrong. The
division is the slow kind on purpose - bit by bit long division, 2048 shifts at worst, because
it is short enough to read and a limb-by-limb version is where a subtle carry bug would hide.
Its quotient truncates towards zero and its remainder takes the dividend's sign, the way C
divides, so the expected values are built from the magnitudes rather than taken from Python's
floor division.

```
420 of 420 answers agree with Python
```

`tests/test_bigint.HC` is the hand-checked half: 2^64, 2^127+1, (2^64-1)^2, 20!, 80! (119
digits), subtraction that goes negative both ways, a negative product, the three comparison
outcomes, and division with its remainder - 10^30/7, (2^64-1)/(2^32+1), a negative dividend
where the quotient truncates towards zero and the remainder keeps the dividend's sign, and a
divisor of zero, which answers zero rather than faulting. It has no C twin, because a second bignum in C would be a second
implementation rather than a check; `verify.sh` says which script checks it instead.

Two bugs of my own turned up in it, both about signs. `BigMul` cleared `r->neg` before
reading `a->neg`, and `r` may be `a`, so a product's sign was lost; and `BigFromStr` set the
sign on the value before multiplying it up from zero, where zero has no sign to carry. Both
were caught by the Python check, not by the hand-written test.

## The heap, and why there is one

TempleOS gives a task a fixed address space and the kernel carves it up; HolyC never had
a `malloc` of its own. `mem.HC` keeps that shape: one static 256 KiB pool, one bump
pointer, 8-byte alignment, memory zeroed before it is handed out, and `NULL` plus a
counter when an allocation does not fit. `MemInit` gives every byte back at once, which
is the whole point of an arena: a program that builds a tree, walks it and starts again
does not need a free list.

The second reason was a bug, and it is worth writing down because it is fixed. A call
whose result is assigned used to be compiled with the destination address pushed on the
stack before the call and never popped, so `rsp` was 8 off 16-byte alignment at the
`call`. Functions that never touch aligned memory did not notice (`r = abs(-7)` answered
correctly), but glibc's `malloc` did: `p = malloc(16)` compiled, linked and segfaulted on
the first store. The generated code was `lea rax,[rbp-8]; push rax; ...; call malloc`
with `rsp % 16 == 8`. It was reported to the backend lane with that repro and fixed in
commit `bcd33e9`, "Keep the stack aligned at a call whose result is assigned"; the same
program now exits with the value it stores, and the library still does not call the host
allocator, because a fixed pool is the model this language has and it costs no call at
all.

## How it is checked

Two commands, both of which need gcc and a built compiler.

`stdlib/run.sh` builds every test with the compiler, links it with gcc, runs it and
expects exit code 42. A test returns 42 when every check inside it passed and 1 when one
did not, so the exit code is the answer and nothing has to be read by eye.

```
ok   test_bigint (19 lines)
ok   test_fmt (19 lines)
ok   test_fmtfloat (15 lines)
ok   test_fmtexp (10 lines)
ok   test_fmtg (11 lines)
ok   test_fmtshort (13 lines)
ok   test_fmtparse (12 lines)
ok   test_lexnum (16 lines)
ok   test_lex (171 lines)
ok   test_list (24 lines)
ok   test_map (21 lines)
ok   test_math (39 lines)
ok   test_mem (25 lines)
ok   test_parse (55 lines)
ok   test_parse_shapes (7 lines)
ok   test_pvec (14 lines)
ok   test_rmap (16 lines)
ok   test_rvec (13 lines)
ok   test_smap (19 lines)
ok   test_smapr (16 lines)
ok   test_sort (15 lines)
ok   test_str (48 lines)
ok   test_vec (24 lines)
all 23 stdlib tests passed
```

`stdlib/verify.sh` is the one that can catch a test that agrees with itself. Every test
has a twin under `stdlib/c/`, written in plain C, doing the same operations with a
different implementation on purpose:

- `test_str.c` uses `strlen`, `strcmp`, `strstr`, `strchr`, `strtoll` and `snprintf`.
- `test_sort.c` sorts with libc's `qsort` and searches by linear scan, where the
  HolyC++ test sorts with its own quicksort and searches by binary search.
- `test_map.c` is not a hash table at all. It is two arrays and a linear scan, so a key
  that the hash table puts in the wrong slot has nowhere to hide. `test_smap.c` does the
  same for string keys, with `strdup` and `strcmp` over a flat list.
- `test_list.c` allocates its nodes with `malloc` and frees them; the HolyC++ list takes
  them from the arena.
- `test_vec.c` grows with `realloc`; `test_mem.c` implements the documented arena rule
  over one `malloc`'d block.
- `test_lex.c` is one switch-driven scanning loop, where the HolyC++ lexer is a set of
  small functions; both tokenize the same HolyC function and print all 79 lines.
- `test_smapr.c` is a flat list of `strdup`d names with `malloc`d records; the HolyC++
  table hashes the name and copies the record into its own byte array.

Both programs print one line per answer and the lines must match:

```
ok   test_bigint: no C twin, checked by bignum_check.py against Python's integers
ok   test_fmt agrees with gcc (19 lines)
ok   test_fmtfloat agrees with gcc (15 lines)
ok   test_fmtexp agrees with gcc (10 lines)
ok   test_fmtg agrees with gcc (11 lines)
ok   test_fmtshort: no C twin, checked by fmt_sweep.py --shortest against Python's repr
ok   test_fmtparse: no C twin, checked by fmt_sweep.py --parse against Python's float()
ok   test_lexnum: no C twin, checked by lex_fuzz.py against the compiler's own lexer
ok   test_lex agrees with gcc (171 lines)
ok   test_list agrees with gcc (24 lines)
ok   test_map agrees with gcc (21 lines)
ok   test_math agrees with gcc (39 lines)
ok   test_mem agrees with gcc (25 lines)
ok   test_parse: no C twin, checked by parse_check.py against the compiler
ok   test_parse_shapes: no C twin, checked by parse_check.py against the compiler
ok   test_pvec agrees with gcc (14 lines)
ok   test_rmap agrees with gcc (16 lines)
ok   test_rvec agrees with gcc (13 lines)
ok   test_smap agrees with gcc (19 lines)
ok   test_smapr agrees with gcc (16 lines)
ok   test_sort agrees with gcc (15 lines)
ok   test_str agrees with gcc (48 lines)
ok   test_vec agrees with gcc (24 lines)
all 17 stdlib tests agree with gcc
```

That is 500 lines of agreement across seventeen twins. Two of the lines caught
real work while this lane was being written: a `printf` whose two arguments were a call
and the variable that call writes has unspecified order in C (the twin printed the old
value, the HolyC++ print statement printed the new one), so the test was rewritten to
call first and print second rather than leaning on argument order.

A pass that needs a temporary region says so:

```c
Scratch sc;
ScratchBegin(&sc);
... build whatever the pass needs ...
ScratchEnd(&sc);
```

Everything allocated between the two calls is gone, and the rest of the arena is
untouched. A parser that allocates a syntax tree per expression and throws it away has
exactly this shape.

One compiler bug turned up while writing the character-literal branch, and it is fixed.
A char literal holding an escaped single quote read as zero:

```c
if (c == '\'')   // used to compile as `c == 0`
```

`'\n'` was 10, `'\t'` 9, `'\r'` 13, `'\\'` 92, `'\"'` 34, all correct; only the escaped
quote was wrong. It was reported to the parser lane with the numbers and fixed in commit
`a75b091`, "Read the quote character, and print a statement that is one string"; the same
probe answers 39 now. The scanner still compares against `LEX_SQUOTE` (39) rather than a
char literal, because a number is what it means there, and the C twin spells it the C way,
so the two agree either way.

## The parser

`parse.HC` builds a tree from the token stream. The tree is one flat array of `ParseNode`
records and a child is an index into that array, with each child pointing at its next
sibling, so a parse allocates a handful of blocks and there is nothing to walk with
pointers or free node by node.

```c
Parser p;
I64 funcs, stmts;
ParseInit(&p, source);
ParseProgram(&p);
ParseCount(&p, &funcs, &stmts);
ParseDump(&p, 0, 0, buf, 64);   // one node per line, two spaces per level
```

It covers functions, blocks, `if`/`else`, `while`, `for`, `return`, declarations with
several declarators, calls, indexing, member access with `.` and `->`, postfix `++` and
`--`, compound assignment, and the C precedence ladder from `||` down through `*`. It does
not build types, so `class`, `union` and `enum` bodies are skipped whole, and a statement
it does not know reports the line it stopped on rather than guessing.

`stdlib/parse_check.py` is its check, and the oracle is the compiler's own parser:
`holycpp parse` prints "N items, M functions, S statements, E errors", and the script runs
the same file through the HolyC++ parser and compares the function and statement counts.

```
125 files agree, 0 differ, 0 skipped
```

Every one of the 125 example files now parses to exactly the function and statement counts
the Rust parser produces, up from 40 in the first pass, 81 in the second and 103 in the
third.

The fourth pass was the declarator grammar, done properly: a declarator is stars, a name,
and the suffixes that bind tighter than the stars - an array dimension and a parameter list
- with a parenthesised declarator for the function-pointer shapes. That covered
`I64 (*fp)(I64)`, `I64 (*t[2])(I64,I64)`, `I64 (*Pick())(I64)` with and without a body, and
`P (*fp)() = mk;` as a variable rather than a function. The rest was HolyC spelling: the
exponent operator, `switch [b]`, hole arguments, a comma list of initialisers without
braces, a comma list as a `for` step, and bare assembly instructions (`PUSHFD` on its own
line with no semicolon) whose list is copied from the compiler's own.

A file the corpus does not contain is what `lex_fuzz.py` is for: it writes random HolyC-ish
files from a fixed seed - identifiers, keywords, every operator, strings with escapes, character
literals, comments, directives, and numbers in every base with separators - and runs
`corpus_check.py` over them, so a run says the same thing every time and a disagreement names
the file and the first token that differs.

```
$ ./lex_fuzz.py --files 60 --tokens 60
60 of 60 random files tokenize the same in both lexers
```

It earned its place on the first run: it found that this lexer split `0o17` into `0` and `o17`
and `1_000_000` into `1` and `_000_000`, where the compiler's lexer reads each as one number.
Both are fixed - base eight in either case, and `_` separators in any base and in a float's
fraction - and `tests/test_lexnum.HC` pins sixteen forms, checking the value as well as the kind
and that no second token is left over.

`parse_fuzz.py` does the same for the parser: random programs - functions, declarations,
assignments, `if`/`else`, `while`, `for`, `switch`, calls, indexing and the operator ladder -
built from a fixed seed and counted by both parsers through `parse_check.py`.

```
$ ./parse_fuzz.py --files 80 --statements 14
80 of 80 random programs parse to the same counts
```

It found a real one once it learned to write more shapes - classes with fields, `doc->field`,
`sizeof`, casts, function pointers, array initialisers and nested conditionals:

```
FAIL pfuzz052.HC: compiler 3 functions 167 statements, stdlib 1 functions 15 statements
```

The line was `j = (838) ? (81.58) : (Size(474)) & (tmp) ? (doc->a) : (...);`. In C the third
operand of `?:` is itself a conditional expression, so the `&` binds to the `Size(474)` and
everything after it is the false branch; this parser read the third operand as an assignment
expression, so the second `?` had nowhere to go and the parse stopped. Fixed, and
`tests/test_parse_shapes.HC` pins the shape.

Widening it again - `do`/`while`, labels and `goto`, a `for` with its own declaration, `case
1...5`, `try`/`catch`, `typedef` names, an enum constant as a dimension, and a comma expression -
found the second bug in the same minute: `count = ((1.5) ? (2 * doc[4]) : (3), 4.5);` stopped at
the `,` because a parenthesised expression was read as one expression and nothing else. A comma
expression is now read to the close, with every operand kept in the tree.

A third widening - member access through a call and a chain (`G(3).a`, `doc->next->a`,
`t[2].b`), nested brace initialisers, `U8 *s = "text"`, `switch [x]`, `#help_index` and `#define`
lines - found nothing, across six seeds of thirty programs at twenty statements each. That is
worth as much as a find and less satisfying to report: the parser now agrees on 180 generated
programs it has never seen, and the shapes it still cannot write are the place to look next.

The first two programs it wrote were wrong in the generator rather than in either parser - a
comment cannot be the body of an `if`, and a compound assignment is `+=` and not `+ =` - which is
its own small reminder that a fuzz check is only as good as what it generates.

The corpus files are the next honest step, and all five of them now parse to exactly the
compiler's counts:

```
ok   ACInit.HC: 7 functions, 145 statements
ok   BgtFile.HC: 3 functions, 140 statements
ok   CExts.HC: 22 functions, 0 statements
ok   DocFile.HC: 12 functions, 326 statements
ok   DocPutS.HC: 9 functions, 328 statements
5 files agree, 0 differ, 0 skipped
```

Those are 145, 140, 0, 326 and 328 statements of real TempleOS code, and every one of the
five now counts the same on both sides. What got them there:

- A type of more than one word. `_extern CMP_TEMPLATES U32 cmp_templates[1];` names a macro,
  a type and a variable, and the parser decides where the type ends by counting the names
  left before the declarator ends - at a `;`, `,`, `=` or a closing bracket, and only at
  depth zero, because `I64 a[B*20];` has three names in it and one declarator.
- `import` is a directive and not a function: `holycpp parse` keeps the line as an item and
  counts no function, and this parser now does the same.
- A type where an argument would go: `cnt=*ptr(I64 *)++;`. The cast reader used to take the
  `)` that closed the call, so the call never ended; an argument that is a type name, its
  stars and then `)` or `,` is now read as an argument and the `++` lands on the call.
- The handler after `catch` is parsed and not counted, because the compiler's parser reads
  `try <block>` as the block and drops the handler it parsed (`parser.rs`, `Kind::KwTry`:
  `let _ = self.parse_stmt();`), so its counter never sees one. The handler stays in this
  tree; only the count follows the compiler, which is what took `ACInit.HC` from 147 to 145.

`CExts.HC` was the last hold-out and the gap was in the compiler's parser, not in this one:
a run of attributes in front of a built-in type (`_extern CMP_TEMPLATES U32 x[1];`,
`SYS_CODE_BP U32 **x;`) was not read as an attribute run, so the line fell into recovery and
became a statement item - `holycpp parse` on that one line said "2 items, 0 functions,
1 statements" where a declaration is one item and no statements. It was reported with the
boundary measured line by line (an Ident type after the attribute worked, a built-in type did
not) and fixed in the compiler in `1ed1345`, "Read an attribute in front of a built-in type",
and `8fefa08`, "Read a run of attributes before a built-in type". `CExts.HC` now counts 22
functions and 0 statements on both sides, and this parser needed no change for it.

`tests/test_parse_shapes.HC` is the test that holds the new shapes still: five snippets, each
parsed on its own, with the counts `holycpp parse` prints for the same text. The first of the
five, the macro in front of a type, asserts this parser's count rather than the compiler's and
says why in a comment.

The third pass added the statement forms and the rest of the expression grammar: `switch`
with `case`/`case 1...5`/`default`, `do`/`while`, labels, `goto`, `break`, `continue`, the
conditional operator, casts of a user type written with a star, nested brace initialisers,
`typedef` lines skipped by line, a declaration as a `for` init (not counted, because the
compiler's counter does not count it), and the shift level wired into the relational level,
which had been dead code: `a>>1` did not parse at all until `ParseRel` called `ParseShift`.

What the second pass added, in the order the histogram asked for it: one parameter at a time
so a comma is not eaten by the declarator list, any number of array suffixes, stars before a
function name, brace initialisers, three-character compound assignment, casts of the built-in
types, the shift and bitwise levels of the precedence ladder, prefix `++` and `--`, default
argument values, `#include` lines skipped by line, and a declaration counted by its
declarators rather than by its children (the initialiser is a child too, and counting it
turned `U32 a=4000000000;` into three statements).

One counting rule had to be copied rather than invented: the compiler folds every
declarator after the first into its own declaration inside a nested block, so `I64 a, b, c;`
is five statements there. `ParseCountStmts` counts the same shape, which is why `fib.HC`
answers 2 functions and 12 statements on both sides.

`tests/test_parse.HC` dumps the tree for `fib.HC` and checks those two counts; it has no C
twin, because a second parser in C would be a second implementation rather than a check,
and `verify.sh` says so instead of pretending.

## The examples

`examples/stdlib_map.HC`, `stdlib_text.HC`, `stdlib_queue.HC`, `stdlib_tokens.HC` and
`stdlib_lex.HC` are the first programs written against the library instead of against the
compiler, and `examples/run.sh` carries them:

```
check stdlib_map 246
check stdlib_text 137
check stdlib_queue 155
check stdlib_tokens 245
check stdlib_lex 193
check stdlib_fmt 140
check calc 64
```

Each expected code is an independent computation of the same answer: the sum of `k*k`
for `k < 500` modulo 251, the sum of ten numbers parsed out of a line modulo 256, a
checksum of forty generated values after a sort, the sum of name length times value over
five `name=value` pairs modulo 251, and a token count times weight over a 92-token HolyC
function modulo 251, and the sum of every byte of a five-row report modulo 251. Each was
computed by an independent scan in Python before the program ran. The programs print their
intermediate work as well (`keys 500 hits 500 sum 41541750`), so a wrong answer shows where
it went wrong.

`calc.HC` is the library doing a job: it tokenizes its own little language with `lex.HC`, evaluates
`+ - * /`, parentheses and unary minus with the precedence everyone expects, and prints each
answer right-aligned in eight bytes through `fmt.HC`. The answer is the sum of every byte
printed, so the layout is checked as well as the arithmetic: Python evaluates the same six
expressions with integers, formats the same `expr %d = %8d` lines and sums them to 5837, and
5837 % 251 = 64 is the expected code.

`stdlib_fmt.HC` is the report: a name left aligned in eight bytes, a count right aligned in
six and a ratio with three places, built with `FmtI64Align` and `FmtF64`, and answered as the
sum of every byte printed. Python formats the same five rows with `"%-8s%6d%8.3f"` and sums
them to 6164, so 6164 % 251 = 140 is the expected code, and the program prints the same five
lines to show where a disagreement would come from.

Writing it turned up a compiler bug, now fixed. A call whose result is added into a local,
where the callee itself prints, crashed the compiled program:

```c
I64 Row(I64 c)
{
  "x %d\n", c;
  return c;
}
I64 Main()
{
  I64 t;
  t = 0;
  t = t + Row(5);   // segfault: the left side went on the stack without room for it
  return 0;
}
```

`t = Row(5);` ran fine, and so did the same add when `Row` did not print, and it crashed with
two `I64` parameters or one `F64` parameter alike - so the float ABI was not involved. The
backend lane found it: the left side of the add was pushed without `stack_extra` being
raised for the call, so the call reached `printf` on a misaligned stack and `movaps` faulted.
Fixed in `b0d6734`, "Test: a call inside a binary expression keeps the stack aligned", and
this example keeps the natural shape - the row's answer added into a local - as the check
that it stays fixed.

## What is not here yet

- The lexer has no numeric suffixes (`0x10u`, `1.5f`), no `$LK,"...",A="..."$` DolDoc link
  as a single token, and no `#define` handling. Neither corpus set needs them, but a
  compiler reading its own source will.
- `RMapGet` returns a pointer into the table, which a grow invalidates. A caller that
  holds one across a put is wrong, and the file says so; a version that returns a copy
  is the safe shape.
- Strings are `U8*` and nothing owns them. A `Str` with a length and an arena-backed
  buffer is the next file, and it is the one a parser will want.
- No file I/O. `fmt.HC` writes integers in any base and floats four ways - fixed places,
  exponent form, `%g` at a stated precision, and the shortest round-trip form - and reads
  decimal text back, all exactly and over the whole range of a double. What it does not do is
  read or write anything but decimal: no hexadecimal floats, and no infinity or NaN text.
- `MemAllocHost` and `MemFreeHost` forward to the C ABI's `malloc` and `free` for a block
  that outgrows the pool, and `test_mem` proves it with a 1 MiB block written at its last
  byte. There is no `MemAllocHostZeroed`, and no size accounting on host blocks.
- `Vec` and `Str` leave the old block behind when they grow, and `VecFree`/`StrFree` hand
  every block back at once through `MemRelease`. A per-structure free of the last block
  would need an allocator that remembers its blocks, which this arena deliberately does
  not.
- The library is one include of everything. Splitting `std.HC` into `std/io.HC` and so
  on waits on the preprocessor supporting a directory search beyond `--include`.

## The rule this lane works by

Measured numbers only. A claim in this file either names a command that prints it or a
number that a C twin produced independently, and `run.sh` and `verify.sh` are the two
commands. If a future change to the compiler breaks the library, one of them goes red.
