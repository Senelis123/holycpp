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
| `stdlib/vec.HC` | a growable `I64` array: `VecInit`, `VecReserve`, `VecPush`, `VecGet`, `VecSet`, `VecIn`, `VecPop`, `VecLen`, `VecCap`, `VecData`, `VecClear`, `VecSum`, `VecIndexOf`, `VecFree`, and `PVec`, the same array holding pointers (`PVecInit`, `PVecReserve`, `PVecPush`, `PVecGet`, `PVecSet`, `PVecIn`, `PVecPop`, `PVecLen`, `PVecCap`, `PVecData`, `PVecClear`, `PVecFree`), and `RVec`, the same array holding records inline (`RVecInit`, `RVecReserve`, `RVecPush`, `RVecGet`, `RVecSet`, `RVecIn`, `RVecLen`, `RVecCap`, `RVecSize`, `RVecClear`, `RVecFree`) |
| `stdlib/list.HC` | a linked list and the queue it makes: `ListInit`, `ListPush`, `ListPushFront`, `ListPopFront`, `ListPopBack`, `ListLen`, `ListAt`, `ListIn`, `ListIndexOf`, `ListSum`, `ListReverse`, `ListClear` |
| `stdlib/sort.HC` | `SortInsertion`, `SortQuick`, `Sort`, `SortSorted`, `SortSearch`, `SortCount` |
| `stdlib/map.HC` | a hash map from `I64` to `I64` (`MapInit`, `MapPut`, `MapGet`, `MapHas`, `MapDel`, `MapLen`, `MapCap`, `MapClear`, `MapValueSum`, `MapHash`), and `SMap` with `U8*` keys that are copied into the arena on the way in (`SMapInit`, `SMapPut`, `SMapGet`, `SMapHas`, `SMapDel`, `SMapLen`, `SMapCap`, `SMapClear`, `SMapValueSum`, `SMapKeyBytes`, `SMapHash`), `RMap` for records of a fixed size copied by byte (`RMapInit`, `RMapPut`, `RMapGet`, `RMapHas`, `RMapDel`, `RMapLen`, `RMapCap`, `RMapSize`), and `SMapR`, the two together: string keys, record values (`SMapRInit`, `SMapRPut`, `SMapRGet`, `SMapRHas`, `SMapRDel`, `SMapRLen`, `SMapRCap`, `SMapRSize`) |
| `stdlib/lex.HC` | a tokenizer over `U8*`: `LexInit`, `LexNext`, `LexLexeme`, `LexCount`, `LexKindName`, and the `Token` and `Lexer` classes. Identifiers, keywords, decimal and `0x` numbers, string literals with escapes, character literals of up to eight characters (`$$`, `ab`), float literals with fractions and exponents (`1.5`, `1e18`), the multi-character operators, `//` and `/* */` comments, backslash line continuation, a line counter, and `LexUnescape` for the bytes a string token actually means |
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
ok   test_lex (163 lines)
ok   test_list (24 lines)
ok   test_map (21 lines)
ok   test_math (39 lines)
ok   test_mem (25 lines)
ok   test_pvec (14 lines)
ok   test_rmap (16 lines)
ok   test_rvec (13 lines)
ok   test_smap (19 lines)
ok   test_smapr (16 lines)
ok   test_sort (15 lines)
ok   test_str (48 lines)
ok   test_vec (24 lines)
all 13 stdlib tests passed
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
ok   test_lex agrees with gcc (163 lines)
ok   test_list agrees with gcc (24 lines)
ok   test_map agrees with gcc (21 lines)
ok   test_math agrees with gcc (39 lines)
ok   test_mem agrees with gcc (25 lines)
ok   test_pvec agrees with gcc (14 lines)
ok   test_rmap agrees with gcc (16 lines)
ok   test_rvec agrees with gcc (13 lines)
ok   test_smap agrees with gcc (19 lines)
ok   test_smapr agrees with gcc (16 lines)
ok   test_sort agrees with gcc (15 lines)
ok   test_str agrees with gcc (48 lines)
ok   test_vec agrees with gcc (24 lines)
all 13 stdlib tests agree with gcc
```

That is 437 lines of agreement across thirteen tests. Two of the lines caught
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

One compiler bug turned up while writing the character-literal branch, and it is worth
recording because the library works around it. A char literal holding an escaped single
quote reads as zero:

```c
if (c == '\'')   // compiled as `c == 0`
```

`'\n'` is 10, `'\t'` is 9, `'\r'` is 13, `'\\'` is 92, `'\"'` is 34, all correct; only
the escaped quote is wrong. The scanner compares against `LEX_SQUOTE` (39) instead, and
the C twin compares against `'\''` the way C does, so the two still agree.

## The corpus check

`stdlib/corpus_check.py` runs both lexers over the same file and diffs the token texts:
the compiler's Rust lexer through `holycpp lex`, and the HolyC++ lexer by embedding the
file in a generated program and printing every token. The Rust side drops its `Eof`
token, because the HolyC++ lexer signals the end by returning zero.

```
ok   ACInit.HC: 850 tokens, the same sequence
ok   BgtFile.HC: 935 tokens, the same sequence
ok   CExts.HC: 536 tokens, the same sequence
ok   DocFile.HC: 2317 tokens, the same sequence
ok   DocPutS.HC: 1984 tokens, the same sequence
```

6,622 tokens of real TempleOS code, and the two streams are the same sequence of strings
in all five files. The same check over the whole example set is 123 more files and 11,400
tokens, every one identical:

```
stdlib/corpus_check.py ../corpus/files/*.HC     5 files,   6,622 tokens, all the same
stdlib/corpus_check.py ../examples/*.HC       123 files,  11,400 tokens, all the same
``` Getting there found three things the scanner was missing, each one
visible only because the two streams were compared: a backslash at the end of a line joins
it to the next (`public U8 *dol_doc_files[] = { "..."\`), `..` is one token, and a
character constant can hold more than one character (`'$$'`).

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
```

Each expected code is an independent computation of the same answer: the sum of `k*k`
for `k < 500` modulo 251, the sum of ten numbers parsed out of a line modulo 256, a
checksum of forty generated values after a sort, the sum of name length times value over
five `name=value` pairs modulo 251, and a token count times weight over a 92-token HolyC
function modulo 251. Each was computed by an independent scan in Python before the
program ran. The programs print their intermediate
work as well (`keys 500 hits 500 sum 41541750`), so a wrong answer shows where it went
wrong.

## What is not here yet

- The lexer has no numeric suffixes (`0x10u`, `1.5f`), no `$LK,"...",A="..."$` DolDoc link
  as a single token, and no `#define` handling. Neither corpus set needs them, but a
  compiler reading its own source will.
- `RMapGet` returns a pointer into the table, which a grow invalidates. A caller that
  holds one across a put is wrong, and the file says so; a version that returns a copy
  is the safe shape.
- Strings are `U8*` and nothing owns them. A `Str` with a length and an arena-backed
  buffer is the next file, and it is the one a parser will want.
- No file I/O, no formatting beyond `I64ToStr`, no float formatting.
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
