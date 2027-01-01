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
| `stdlib/mem.HC` | the arena: `MemInit`, `MemAlloc`, `MemUsed`, `MemLeft`, `MemPeak`, `MemFailures` |
| `stdlib/math.HC` | `MathAbs`, `MathMin`, `MathMax`, `MathClamp`, `MathSign`, `MathGcd`, `MathPow`, `MathIsqrt`, `MathSum` |
| `stdlib/str.HC` | `StrLen`, `StrCmp`, `StrEq`, `StrCopy`, `StrCat`, `StrFind`, `StrChr`, `StrStartsWith`, `StrToI64`, `I64ToStr`, `StrReverse`, `StrCount` |
| `stdlib/vec.HC` | a growable `I64` array: `VecInit`, `VecReserve`, `VecPush`, `VecGet`, `VecSet`, `VecIn`, `VecPop`, `VecLen`, `VecCap`, `VecData`, `VecClear`, `VecSum`, `VecIndexOf` |
| `stdlib/list.HC` | a linked list and the queue it makes: `ListInit`, `ListPush`, `ListPushFront`, `ListPopFront`, `ListPopBack`, `ListLen`, `ListAt`, `ListIn`, `ListIndexOf`, `ListSum`, `ListReverse`, `ListClear` |
| `stdlib/sort.HC` | `SortInsertion`, `SortQuick`, `Sort`, `SortSorted`, `SortSearch`, `SortCount` |
| `stdlib/map.HC` | a hash map from `I64` to `I64`: `MapInit`, `MapPut`, `MapGet`, `MapHas`, `MapDel`, `MapLen`, `MapCap`, `MapClear`, `MapValueSum`, `MapHash` |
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

There is a second reason, and it is a measured one. A call whose result is assigned is
compiled with the destination address pushed on the stack before the call, and the push
is never popped before the call, so `rsp` is 8 off 16-byte alignment at the `call`
instruction. Functions that do not touch aligned memory do not notice (`r = abs(-7)`
answers correctly), but glibc's `malloc` does:

```c
extern U8 *malloc(I64 n);
I64 Main()
{
  U8 *p;
  p = malloc(16);
  p[0] = 7;
  return p[0];
}
```

compiles, links, and segfaults on the first store. The generated code is
`lea rax,[rbp-8]; push rax; ...; call malloc` with `rsp % 16 == 8`. That belongs to the
backend lane, and it is why this library owns its memory instead of asking the host for
it: an arena needs no call at all.

## How it is checked

Two commands, both of which need gcc and a built compiler.

`stdlib/run.sh` builds every test with the compiler, links it with gcc, runs it and
expects exit code 42. A test returns 42 when every check inside it passed and 1 when one
did not, so the exit code is the answer and nothing has to be read by eye.

```
ok   test_list (24 checks)
ok   test_map (21 checks)
ok   test_math (39 checks)
ok   test_mem (13 checks)
ok   test_sort (15 checks)
ok   test_str (34 checks)
ok   test_vec (22 checks)
all 7 stdlib tests passed
```

`stdlib/verify.sh` is the one that can catch a test that agrees with itself. Every test
has a twin under `stdlib/c/`, written in plain C, doing the same operations with a
different implementation on purpose:

- `test_str.c` uses `strlen`, `strcmp`, `strstr`, `strchr`, `strtoll` and `snprintf`.
- `test_sort.c` sorts with libc's `qsort` and searches by linear scan, where the
  HolyC++ test sorts with its own quicksort and searches by binary search.
- `test_map.c` is not a hash table at all. It is two arrays and a linear scan, so a key
  that the hash table puts in the wrong slot has nowhere to hide.
- `test_list.c` allocates its nodes with `malloc` and frees them; the HolyC++ list takes
  them from the arena.
- `test_vec.c` grows with `realloc`; `test_mem.c` implements the documented arena rule
  over one `malloc`'d block.

Both programs print one line per answer and the lines must match:

```
ok   test_list agrees with gcc (24 lines)
ok   test_map agrees with gcc (21 lines)
ok   test_math agrees with gcc (39 lines)
ok   test_mem agrees with gcc (13 lines)
ok   test_sort agrees with gcc (15 lines)
ok   test_str agrees with gcc (34 lines)
ok   test_vec agrees with gcc (22 lines)
all 7 stdlib tests agree with gcc
```

That is 168 lines of agreement across seven data structures. Two of the lines caught
real work while this lane was being written: a `printf` whose two arguments were a call
and the variable that call writes has unspecified order in C (the twin printed the old
value, the HolyC++ print statement printed the new one), so the test was rewritten to
call first and print second rather than leaning on argument order.

## The examples

`examples/stdlib_map.HC`, `examples/stdlib_text.HC` and `examples/stdlib_queue.HC` are
the first programs written against the library instead of against the compiler, and
`examples/run.sh` carries them:

```
check stdlib_map 246
check stdlib_text 137
check stdlib_queue 155
```

Each expected code is an independent computation of the same answer: the sum of `k*k`
for `k < 500` modulo 251, the sum of ten numbers parsed out of a line modulo 256, and a
checksum of forty generated values after a sort. The programs print their intermediate
work as well (`keys 500 hits 500 sum 41541750`), so a wrong answer shows where it went
wrong.

## What is not here yet

- `map.HC` maps `I64` to `I64` only. A generic map needs either a size parameter and
  `memcpy`-style byte moves or a macro layer, and the language has neither yet.
- Strings are `U8*` and nothing owns them. A `Str` with a length and an arena-backed
  buffer is the next file, and it is the one a parser will want.
- No file I/O, no formatting beyond `I64ToStr`, no float formatting.
- `Vec` leaves the old block behind when it grows. That is the arena's price and it is
  documented in the file; a `VecFree` that rolls the arena back to a saved mark is the
  fix, and it needs `MemMark`/`MemRelease`, which is two functions and a saved offset.
- The library is one include of everything. Splitting `std.HC` into `std/io.HC` and so
  on waits on the preprocessor supporting a directory search beyond `--include`.

## The rule this lane works by

Measured numbers only. A claim in this file either names a command that prints it or a
number that a C twin produced independently, and `run.sh` and `verify.sh` are the two
commands. If a future change to the compiler breaks the library, one of them goes red.
