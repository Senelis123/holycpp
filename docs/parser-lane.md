# The front-end lane: parser and checker

This is the working record of the lane that owns `parser.rs`, `sema.rs` and the
tests that hold them. The backend lane keeps its own notes; `README.md` is where a
measured result goes once it is worth the whole project knowing, and this file is
where the numbers are kept while they are still being chased.

Rule for both lanes: a number here was measured with the command printed beside it,
on the 507-file TempleOS mirror (`corpus/sample.py` lists the whole tree, `fetch.py`
pins what is committed). Nothing is claimed that was not run.

## The baseline this lane measures against

```sh
git clone https://github.com/cia-foundation/TempleOS     # or the 507 .HC/.HH files
cargo build --release
./target/release/holycpp files <mirror>
```

2027-01-01, before this lane's first change:

```
507 files read, 507 parsed, 507 type-checked, 359 compiled to assembly
```

So the front end sees every file: no file is lost to the parser or the checker. The
148 files that do not reach assembler are backend refusals, and the list of them is
the backend lane's work. What the front end still owes is different: it parses a
shape and quietly drops part of it, which no count of parsed files can show.

## 2027-01-01: a function pointer's signature survives the parser

`F64 dadd(F64,F64); F64 (*dp)(F64,F64)=dadd; dp(7,1.25)` answers 1.25 where gcc
answers 8.25. The cause was here: the parser read the declarator `(*dp)`, then found
the end of the signature by counting parentheses and threw the parameter list away.
A call through a pointer therefore had no parameter types, and an argument written
as an `I64` reached an `F64` parameter unconverted.

What changed: both places that parse a function-pointer declarator (a declaration
and a parameter) now parse the signature with `parse_params` and keep it.

Measured:

- 112 function-pointer signatures in 25 of the 507 corpus files, counted by parsing
  every file and summing `program.fn_sigs.len()`.
- The corpus does not move: `507 read, 507 parsed, 507 type-checked, 359 compiled`,
  the same four numbers as before the change. Replacing the parenthesis count with a
  real parse could have refused signatures the count used to skip; it refuses none.
- Tests: 205 before, 210 after. The five new ones are in `tests/parser.rs` and cover
  a declaration, a parameter, a pointer-and-varargs signature, two pointers in one
  statement, and a plain pointer that must not answer a signature.

Where the signature lives: `ast::FnSigs`, a table on `ast::Program`, keyed by the
span the parser gives the pointer type. That span is the `(` of the pointer's own
declarator, which is unique, so `F64 (*a)(F64), (*b)(I64);` keeps two signatures
instead of one overwriting the other.

It is not a field on `ast::Type`, which is the shape it wants to be, because `Type`
is built in twenty-four places inside `codegen.rs` and every one of them would have
to name the new field. The backend lane is writing that file in parallel and a
commit that rewrites twenty-four of its lines is a collision, not a change. Moving
the table onto `Type` is mechanical once the two lanes converge, and this note is
the reminder.

One line of `codegen.rs` did change: `&Program { items: Vec::new() }` became
`&Program::default()`, because a `Program` literal cannot leave a field unnamed. No
logic in that file was touched.

`I64 (*Pick())(I64)`, a function that returns a function pointer, used to drop the
trailing signature: that declarator returned before the signature was read. It is
kept now, on the return type, so a call through `Pick()`'s result converts its
argument the way a call through a declared pointer does. A test holds it. The corpus
does not move for it (no corpus call goes through such a return value), which is why
it is a test and not a number.

Still open in this area:

- A call through a pointer is not type-checked against its signature; `sema` counts
  arguments against a function's declared parameters, not a pointer's.
- A call through a pointer is not type-checked against its signature either; `sema`
  counts arguments against a function's declared parameters, not a pointer's.

## 2027-01-01 (second step): a case range's upper bound is a constant

`case IET_REL_I0...IET_IMM_I64:` in `Compiler/CMain.HC` reached the backend as
"unknown name IET_IMM_I64" even though the macro is a plain `#define ... 11` in
`Kernel/KernelA.HH` and the tree shares it with every file. The expander refuses to
expand a name that follows a dot, because `s.flags` names a field and rewriting it
renames the field. The second dot of `...` is not a member access, so the upper
bound of every case range was left as a name.

Reproduced in a two-file tree before touching anything: a header with `#define A 3`
and a file using `case 1...A:` failed with "unknown name A" and compiled after the
fix. The dot in front of a member still suppresses expansion, and a test holds both
halves.

Measured on the 507-file mirror, before and after:

```
files mode      359 -> 367 compiled to assembly
backend refusals 2932 -> 2912
project mode    2450 -> 2430 unresolved names
tests           210 -> 212
```

Two files, `compiler/src/preprocess.rs` and `compiler/tests/preprocess.rs`, plus the
new tests. The eight files it unblocks are the ones whose only obstacle was a range
bound in a shared constant.

What the list looks like now, and which part of it is not mine:

```
unknown name TEXT_COLS   x167   declared nowhere in the 507 files
unknown name argc        x122   HolyC binds it in a varargs function; see below
unknown name TEXT_ROWS   x117   declared nowhere in the 507 files
unknown name argv         x83   same as argc
```

`argc` and `argv` are the next real front-end gap, and it is a language rule, not a
lookup: HolyC passes the extra arguments of a `...` function as a count and an
array, and the body names them `argc` and `argv`. The parser records `varargs` on the
`Function` and stops there, so the body's two names resolve to nothing. Binding them
is a decision about the calling convention, which is the backend lane's to make: the
front end can say "this function has two implicit parameters", but the caller has to
build the array. Recorded here, not started.

`TEXT_COLS` and `TEXT_ROWS` are a different kind of number: no file in the mirror
declares them at all, so nothing the front end does will make those files compile.
Stubbing them would be inventing a declaration, which is the one thing this corpus
exists to prevent.

## 2027-01-01 (third step): the quote character, and a statement that is one string

Two bugs from the same probing, both in the front end, both measured the same way.

`'\''` read as zero. `parse_char` stripped every trailing quote with
`trim_end_matches`, so the literal `'\''` became a lone backslash and its value fell
through to 0. `if (c=='\'')` therefore never matched and `"q=%d\n",'\'';` printed 0.
Fourteen lines in the mirror write that literal (`DocHighlight.HC`, `PsalmodyMain.HC`,
`ACDictGen.HC` among them). One quote is stripped at each end now, and `\xNN` - which
the lexer already accepted - reads as the byte it names instead of the letter `x`.
A test pins 39, 92, 10, 97 and 65 for `'\''`, `'\\'`, `'\n'`, `'a'` and `'\x41'`.

`"text\n";` on its own printed nothing. The parser left a statement that is a single
string as a bare string value, and the backend reads a print as a comma expression
that starts with a string, so the value was computed and thrown away. A statement
that is one string is now that comma expression with one element. Probed with
`U0 Main() { if (1) { "yes\n"; } "end\n"; }`, which printed nothing before and prints
both lines now.

Measured: corpus unchanged at `507 read, 507 parsed, 507 type-checked, 367 compiled`
(the two bugs do not decide whether a file compiles), tests 212 -> 214. Printing and
a comparison are the two things a language has to get right before anything else is
worth measuring, so they are worth a fix that moves no corpus number.

## 2027-01-01 (fourth step): the names a `...` function binds

HolyC passes the extra arguments of a function declared with `...` as a count and an
array, and the body reads them as `argc` and `argv` without declaring anything. The
parser recorded `varargs` and stopped there, so every one of those bodies named two
things the tree never declared: 24 of the 507 files stop at the backend on `argc`,
and `argv` is refused 83 times across the tree.

What the front end now says, in the AST: `Function.implicit_params` holds the two
`Param`s, `argc` as `I64` and `argv` as `I64 *`. They sit beside `params` and not in
it, because a call is checked against what the source wrote and the body sees what
the language binds. `argv` is one machine word per argument and not `U8 **`, which
is how the corpus itself writes the pair: `I64 LastFun(I64 argc,I64 *argv)` in
`Compiler/CompilerB.HH` and `StrPrintJoin(U8 *dst,U8 *fmt,I64 argc,I64 *argv)` in
`Kernel/KernelC.HH`. The body decides whether a word is a number (`argv[cur_arg++]`)
or an address (`Char2KeyName(argv[i])`).

`sema` puts the two names in the body's scope with the parameters, so they stop
counting as unresolved.

Measured: project mode 2430 -> 2194 unresolved names (-236, the largest single move
this lane has made on that number), tests 214 -> 218, and `files` mode unchanged at
507 read / 507 parsed / 507 type-checked / 367 compiled. Unchanged is the honest
number: the front end can say the two names exist, but a call still has to build the
array for them to hold anything.

### The half that belongs to the backend

A call to a `...` function must pass the extra arguments as `(I64 argc, I64 *argv)`
after the declared parameters, with the array built at the call site; the callee must
read `argc` and `argv` from those two trailing arguments rather than from `params`.
Until that lands, `argc`/`argv` stay refusals in `files` mode even though the tree
now declares them, and that is the next measurement to watch: the 24 files in that
bucket should compile when the call side lands, not before.

## Where the 140 stand (measured 2027-01-01, after the four steps above)

Every file that does not reach assembler, by its first refusal, deduplicated per
file. The buckets sum to exactly 140, so this is the whole list.

```
  51  unknown name, and the name is declared nowhere in the 507 files
  33  the initialiser of a global is not data this backend can write
  24  unknown name argc / argv                      (front end done; call side is backend)
  15  this member access needs a type the backend cannot resolve yet
   6  this function returns a class of N bytes, but the value is M
   3  the address of a constant is not an address
   3  asm is not supported by the backend yet
   3  concatenated text is not supported by the backend yet
   1  unknown name __DATE__                         (#exe, compile-time execution)
   1  this initialiser is not data the backend can write (second wording)
```

Three of those buckets are one cause each, and each has a minimal repro:

- **The 33.** `sizeof` is not folded in a global initialiser. `I64 g2=sizeof(I64);`
  is refused as "a value that is not a constant", while `I64 g4=4+4;` and
  `I64 g[3]={1,2,3};` compile. Inside a function, `sizeof(CSpriteBase)` from another
  file's header resolves, so the layout is known and only the data path refuses.
- **The 15.** Every sampled file misses on the same base, `DocPut`. That is not a
  variable: `public CDoc *DocPut(CTask *task=NULL)` in `Adam/DolDoc/DocDblBuf.HC` is
  a function whose parameters all have defaults, and HolyC lets it be written without
  parentheses - `DocPut->flags`, and `if (DocPut==doc)` in `Demo/Spy.HC`. `sema`
  already answers a bare function name with its return type; what is missing is
  emitting the call.
- **The 6.** `class MySpring` is defined three times in the mirror with different
  fields: `Demo/Games/Squirt.HC` (one), `Apps/Strut/Strut.HC` (two),
  `Apps/X-Caliber/X-Caliber.HC`. One file's layout is winning for another file's
  class, which is the rule the prelude builder already applies to globals.

The 51 are structural: no front end makes a file compile against a name the corpus
never declares. `TEXT_COLS`, `TEXT_ROWS`, `argc` and `DocPut` were each checked with
`grep -a` over all 507 files - eight of the corpus files are CP437 and a plain grep
skips them as binary, which is how a first version of this count could have been
wrong.

## The class-size bucket, measured (2027-01-01)

Six files stop at "this function returns a class of N bytes, but the value is M". The
sizes were measured by putting `I64 ProbeSize() { return sizeof(<class>); }` beside
the file, in the same directory, so it sees the same tree the file does, and reading
the immediate out of the assembler.

```
Demo/Games/Squirt.HC        MySpring PlaceSpring(...)   sizeof(MySpring) = 104 in Demo/Games
Apps/Strut/Strut.HC         same class name             sizeof(MySpring) = 112 in Apps/Strut
Adam/Opt/Utils/MakeUtils.HC CDirEntry                   sizeof(CDirEntry) = 128, one definition
Apps/X-Caliber/*.HC         Ship TargetGet(...)          sizeof(Ship) = 568 in Apps/X-Caliber
```

`class MySpring` is defined six times with different fields: `Apps/Span/Span.HH`,
`Apps/Strut/Strut.HC`, `Apps/X-Caliber/X-Caliber.HC`, `Demo/Games/MassSpring.HC`,
`Demo/Games/Squirt.HC`, `Demo/Templates/ODE1.HC`. In TempleOS that is legal - one
namespace, one program at a time - and a compiler that lays every class in the tree
out under one name has to pick a winner.

Two cases do not fit the collision story, and they are the useful part:

- `CDirEntry` has one definition (`Kernel/KernelA.HH:2520`) and its measured size
  matches the 128 in the refusal, so in `MakeUtils.HC` the *value's* class is the
  wrong side.
- `Ship` has one definition and measures 568 bytes in its own directory, while the
  refusal says the function returns a class of 5192. `Ship` embeds
  `MyMass p[MASSES_NUM]` and `MySpring s[SPRINGS_NUM]`, so a wrong `MySpring` layout
  changes `Ship`, but 5192 is the *declared return* side there and 568 is the measured
  one - the opposite direction from the `MakeUtils` case.

So this bucket is not one bug: a class's size is taken from a layout that does not
belong to the class the declaration names, in both directions. Start from those two
files, because they are where the duplicate-name explanation fails.

## Does the parser lose anything? (measured 2027-01-01)

A count of parsed functions says nothing about a definition the parser quietly turned
into something else, so the check is a comparison instead: for every file in the
corpus, count the `U0` keywords at column 1 in the token stream (`holycpp lex`) and
compare with the function count (`holycpp parse`).

```
507 files compared
  2 differ, and both are correct: Kernel/KGlbls.HC and Demo/Graphics/WallPaperFish.HC
    have `U0 (*fp_...)(...)` function-pointer declarations, which are not functions
    (KGlbls has 2 U0 tokens and 0 functions, WallPaperFish 3 and 2)
505 agree exactly
```

So no file in the corpus loses a function definition between the lexer and the tree.
The first version of this check used a text heuristic - a column-0 line with a
parenthesis followed by a line holding `{` - and reported 238 files differing, which
is what a heuristic that cannot see inside a multi-line string does: `CtrlsSlider.HC`
prints whole functions as template text inside `DocPrint(doc, "...")` strings, and a
text scan counts them as definitions. The token stream does not make that mistake,
which is why the check uses it.

That leaves the 140 explained by the buckets above and not by anything the parser
drops, which is the claim this lane needed to be able to make.

## `#exe{}`: design and measurement (2027-01-01, nothing built yet)

`#exe{ ... }` runs HolyC at compile time. It is one corpus file's first refusal
(`Demo/Directives.HC`, `__DATE__`) but it is a signature feature and the interpreted
half of the compiler needs the same evaluator, so it is worth a design before a line
of it is written.

### What the corpus actually contains

44 `#exe` occurrences in 18 files, 40 of them well-formed `#exe{...}` blocks. By what
is inside:

```
 4  empty                        `#exe{}` in DocFile.HC, CMain.HC x2, CMisc.HC
 6  compiler switches            `Option(OPTf_GLBLS_ON_DATA_HEAP,ON)`, `PassTrace(0)`
 6  working directory            `Cd(__DIR__);` and `Cd("..");` in the three Make*.HC files
23  StreamPrint                  the six predefined macros and DefineStr.HC
 7  code over globals            `if (!kernel_cfg->mount_ide_auto_hd_let) kernel_cfg->mount_ide_auto_hd_let='C';`
```

None of the 40 blocks contains `for`, `while`, `do`, `switch`, `goto` or `return`, which
is what makes a small statement set honest rather than optimistic. The format
specifiers the blocks actually print are `%d` (14), `%s` (4), `%X` (2), `%0.1f` (1),
`%D` (1), `%T` (1) and `%C` (1).

`Cd` is the one the first draft of this design missed: those six blocks change the
compiler's working directory before the `#include` lines that follow, so the
preprocessor's include search has to honour a compile-time `Cd`, not just a search
path. That belongs in tier 1 beside `StreamPrint`, because without it the three
`Make*.HC` files resolve their includes from the wrong directory.

The six predefined macros are all of the `StreamPrint` kind, in `Kernel/KernelA.HH`:

```
#define __DATE__  #exe{StreamPrint("\"%D\"",Now);}
#define __TIME__  #exe{StreamPrint("\"%T\"",Now);}
#define __LINE__  #exe{StreamPrint("%d",Fs->last_cc->lex_include_stk->line_num);}
#define __CMD_LINE__ #exe{StreamPrint("%d",Fs->last_cc->flags&CCF_CMD_LINE && ...);}
#define __FILE__  #exe{StreamPrint("\"%s\"", ...);}
#define __DIR__   #exe{StreamDir;}
```

### What is there today, measured

- A `#exe{...}` block in a function body is lexed as `Hash`, `Ident "exe"`, then the
  braced tokens, and the parser accepts it as a statement: `U0 F() { #exe{...} I64 x=1; }`
  parses with 3 statements and 0 errors. It is silently dropped.
- A macro body `#define D #exe{StreamPrint("\"x\"",Now);}` does not survive: at the
  use site the raw `#exe{...}` text lands in the source and the parser reports
  "expected an expression, found #". In `Directives.HC` the macro is not expanded at
  all - `is_constant_body` rejects a body that is not a constant, so the name survives
  and the backend reports "unknown name __DATE__".

Both outcomes are worse than a refusal: one drops code, the other breaks the file two
steps away from the cause.

### What it needs

- **Parsing.** `#exe` has to be recognised before the parser, as one directive whose
  body is a braced block of statements. That is a preprocessor job, not a parser one:
  a macro body and a top-level block are the same text and must behave the same.
- **An evaluator.** A value type (integer, float, string), an environment (the
  program's globals plus a few builtins), expressions, and statements: `if`, `else`,
  assignment, blocks, calls. The subset the corpus uses is small: no loops, no
  recursion, no user functions in the 40 blocks.
- **Builtins.** `StreamPrint(fmt,args)` with HolyC's `%D` and `%T` date formats;
  `StreamDir`; `Now` (a `CDate`, which is an `F64` date serial); `Str2Date`,
  `ToF64` and `CDATE_YEAR_DAYS` for `DefineStr.HC`'s arithmetic; `Option` and
  `PassTrace` as compiler switches; `Fs->last_cc->lex_include_stk` for `__LINE__`,
  `__FILE__`, `__DIR__`, `__CMD_LINE__`.
- **Splicing.** When a `#exe` block came from a macro body, its expansion is the text
  the block printed, inserted where the macro was used. That is exactly what makes
  `__LINE__` and `__FILE__` mean the use site rather than the definition site, so the
  evaluator has to run at expansion, not once at definition.

### The smallest honest subset

Tier 1, and it is the whole design of the first commit:

1. `#exe{}` with an empty body does nothing.
2. `#exe{StreamPrint("literal");}` and `#exe{StreamPrint(fmt, <constant>);}` splice
   the printed text at the point of use, including inside a macro body.
3. `Now` reads a clock that can be pinned, so a rebuild is byte-identical.
4. Everything else is refused with its line: "compile-time execution of <construct>
   is not supported yet". Never silently dropped.

Tier 2, after the evaluator exists for the interpreted mode: statements, `if`,
assignment to globals, and the kernel-config blocks that write them. Doing tier 2 as
a second interpreter is the mistake to avoid; the same evaluator should serve both.

### What it touches

`preprocess.rs` (recognise `#exe`, run it, splice the text), a new `src/ct.rs` (value,
environment, builtins, the statement walk), `main.rs` (the compile-time context: the
file/line stack the builtins read, the output sink, the pinned clock), `tests/` (one
per tier-1 construct). `parser.rs` and `sema.rs` change only in that they stop seeing
the block at all.

### What it would and would not fix

It fixes one corpus file's first refusal and it makes the predefined macros real. It
does **not** fix `Demo/Directives.HC` on its own: that file does not include
`KernelA.HH`, so the macro has to reach it through the tree's shared constants, and
`is_constant_body` excludes a body that is not a constant. So `#exe` support needs a
decision beside it: either a `#exe` macro is shared as a body that runs per use, or
that file is refused for a reason worth writing down.

## `#exe` tier 1, first slice: the evaluator (2027-01-01)

`src/ct.rs` holds the compile-time evaluator, with the tier-1 subset and a refusal for
everything else:

- `ct::run(block, clock) -> Result<String, Refusal>` - the text a block printed, or a
  refusal carrying the line it came from.
- Values are `Int`, `Float` and `Str`. Expressions are literals and `Now`; anything
  else is refused by name.
- `StreamPrint` formats `%d`, `%s`, `%X` and `%f` with the widths and precisions the
  corpus uses, `StreamDir` prints nothing for now, and `%D`, `%T`, `%C` are refused
  rather than guessed: those are TempleOS's own date formats, defined in the corpus's
  `StrPrint`, and the honest order is to read that definition before printing a date.
- The clock is passed in (`Clock::pinned(seconds)`) so a build can be reproduced and a
  test can assert exact text. `Now` is a `CDate`; tier 1 uses days from the Unix epoch
  and says so in the code, because TempleOS counts from year 0 and matching that is
  part of the date-format work, not of the clock.

Six tests, all on exact text: an empty block prints nothing, a literal prints, `%d` and
`%s` with two arguments, `Now` reading the pinned clock, `Option(...)` refused with its
line, `%D` refused rather than guessed.

Not wired yet, and that is the next slice: the preprocessor has to recognise
`#exe{...}` before the parser, run it at the point of use (so a macro body means the
use site), splice the printed text, and surface a refusal as a compile error. The
existing `expand_defines_with` returns tokens only, so the refusal needs a channel
before the wiring is honest - which is exactly the decision the design says not to
skip.

## `#exe` tier 1, second slice: the wiring (2027-01-01)

`#exe{...}` now runs, after macro expansion, in both `holycpp files` and `holycpp
build`. `preprocess::run_exe` finds a block, runs it with `ct::run`, and splices the
text it printed in place of the block. A block this compiler cannot run is reported
with its line and stops the file.

Measured cost of the honesty, and it is a cost:

```
before wiring   507 read, 507 parsed, 507 type-checked, 368 compiled
after wiring    507 read, 495 parsed, 495 type-checked, 361 compiled
```

Twelve files stop, and every one of them used to compile with its `#exe` block
silently dropped. By what the block needs:

```
3  `if` over globals     KMain.HC, BlkDev/DskAddDev.HC, KStart16.HC
3  `Cd`                  SerialDev/MakeSerialDev.HC, Mem/MakeMem.HC, BlkDev/MakeBlkDev.HC
3  `Option`              KTask.HC, KExcept.HC, Demo/GlblVars.HC
1  `PassTrace`           Demo/TimeIns.HC
1  arithmetic in a format DefineStr.HC: `StreamPrint("...%0.1f\n", (Now-Str2Date("8/1/2003"))/ToF64(1<<32)/CDATE_YEAR_DAYS)`
```

That is the right trade under the rule this lane works to - a file that compiles with
code removed is a wrong program, and the block that set a kernel global or changed the
include directory was not decorative - but it is a number that went down, so it is
written down here rather than left for someone to find.

`PassTrace` is the one of the five that changes nothing about the program: it turns on
the TempleOS compiler's own tracing. If a later decision wants the count back, that is
the block to accept as a documented no-op, and it is worth exactly one file.

## What a compile-time block prints, read out of the corpus

`%D`, `%T` and `%C` are no longer refused; their formats are read from the corpus's
own `Kernel/StrPrint.HC` rather than guessed (line 347, 352 and 396):

- `%D` is `MPrintDate`: `"%02d/%02d/%02d"` of month, day and `year%100`.
- `%T` is `MPrintTime`: `"%02d:%02d:%02d"` of hour, minute and second.
- `%C` prints an `I64`'s bytes as text, uppercased, up to the first zero byte.

Both date formats take a `CDate`, so `Clock::now()` answers a real TempleOS `CDate`:
days since 1 January 0000 with the time of day in the fraction (719528 days ahead of
the Unix day count). TempleOS adds `local_time_offset` before printing; a compiler
with no timezone table prints UTC, which is at least the same answer on every
machine, and `HOLYC_NOW` pins the whole thing so a build reproduces.

## The one no-op: `PassTrace`

`PassTrace(...)` is accepted as a no-op, by decision, because it provably changes no
program semantics: in TempleOS it prints the compiler's optimizer stages and touches
nothing in the program being built. Its argument is skipped, not evaluated.

The rule for any future one: **a directive may be a no-op only if it provably changes
no program semantics.** Anything that touches semantics still refuses - `Option`
(changes the file's own defaults), `Cd` (changes where later includes resolve),
`if` over globals (branches on state the compiler cannot see). Those refusals are the
honest answer, not a shortcut.

## Sharing a compile-time macro across the tree

TempleOS has one namespace, so a header's `#define` reaches a file that never
includes it. A `#exe` body can be shared the same way, because it runs where the name
is *used*. Only `__DATE__` and `__TIME__` are shared: they are the two predefined
macros whose value cannot depend on the use site. `__LINE__`, `__FILE__` and `__DIR__`
do depend on it, and sharing those only moves their refusal earlier - measured:
sharing all five gave `492 parsed / 360 compiled` against `495 / 379` for the two.

What that buys, measured:

```
before  507 files read, 495 parsed, 495 type-checked, 379 compiled
after   507 files read, 496 parsed, 496 type-checked, 380 compiled
```

`Demo/Directives.HC` gets past `__DATE__` and `%D`, then `__FILE__`, and stops at
`__CMD_LINE__` on its line 7.

## `__FILE__` and `__LINE__`

Both are answered from the use site. `ct::Context` carries the clock, the file being
compiled and the line; `run_exe` builds one per block from the block's own span, and a
block expanded from a macro keeps the span of the place the name was used - which is
the answer TempleOS gives, because it reads the line of the file it is compiling at
the point of use. The two fields the corpus's own definitions read
(`KernelA.HH:2037-2041`) are answered directly: `Fs->last_cc->lex_include_stk->full_name`
is the file and `->line_num` is the line. Any other field refuses by name rather than
guessing a value.

`__DATE__`, `__TIME__`, `__FILE__` and `__LINE__` are shared across the tree.
`__CMD_LINE__` is not shared and not answered: its body is
`Fs->last_cc->flags&CCF_CMD_LINE && Fs->last_cc->lex_include_stk->depth<1`, which needs
`&`, `&&` and `<` in the evaluator before it can be answered honestly. `__DIR__` is
answered when the file is lexed, not by a block.

## Includes: three spellings, one root

`::/X` and a bare `/X` are TempleOS's root, and `~/X` is Home. The compiler is not
told which directory is the root - the tree it is pointed at is often one level
above it - so every ancestor of the file being compiled is tried as the root, and
`~/` tries both `<root>/Home/X` and `<root>/X` because the distributed tree keeps
`HomeLocalize.HC` at the root while a running TempleOS keeps it in `Home/`.

A missing include is still fatal once those forms resolve. A header that is really
not there has to stop the file: compiling without it is the silent drop this lane
exists to prevent.

## The eleven files the policy refuses

`holycpp files` reads 507 files and parses 496. The eleven that stop before the
parser are the compile-time policy, not a bug, and they are worth naming so nobody
hunts them again:

```
Demo/DolDoc/DefineStr.HC            expression `(`
Demo/GlblVars.HC                    Option
Kernel/BlkDev/DskAddDev.HC          if over kernel_cfg
Kernel/BlkDev/MakeBlkDev.HC         Cd
Kernel/KExcept.HC                   Option
Kernel/KMain.HC                     if over kernel_cfg
Kernel/KStart16.HC                  if
Kernel/KStart32.HC                  StreamPrint arguments (asm text)
Kernel/KTask.HC                     Option
Kernel/Mem/MakeMem.HC               Cd
Kernel/SerialDev/MakeSerialDev.HC   Cd
```

`Option`, `Cd` and `if` over mutable kernel state change what the program means, so
they refuse with a line number rather than guess. The two `if` cases branch on
`kernel_cfg`, which is a running kernel's configuration: no compile-time value
exists, and inventing one would be the silent wrong answer.

## One directory spelling

The tree scan keys its preludes and its per-directory constants by the directory it
walked (`./Kernel`), while a single file is named without the prefix (`Kernel/...`).
Those have to be one key: when they were not, `holycpp build <one file>` ran with an
empty prelude and every call to a header's function read as an unknown name.

## Three resolution rules, one shape

TempleOS has one namespace and no cross-file rule, and the corpus relies on that:
`class MyMass` is a checkers piece in one app and a mass in another, `a` is a
`SpanAnimateStruct` in `Span.HH` and a `U8` elsewhere, and many files define their
own `Init`. Project mode merges the tree into one program, so every item carries the
file it came from (`ClassDef.file`, `Function.file`, `VarDecl.file`), and each name
resolves the same way:

1. the definition in the using file,
2. else one in the same directory,
3. else the last definition, which is what a single symbol table gave before.

Forward declarations (`extern class CDoc;`) carry the name with `forward: true` and
no layout, so they can never stand in for the definition that has the fields.

Measured, project mode, each step on top of the last:

```
                       semantic errors   backend refusals
before                        1976             3081
classes by file                239             3081
globals by file                 89             1444
functions by file               63             1110
```

## 2027-01-02: a function flag carries its interrupt number

`Kernel/KernelB.HH` declares the routines the compiler calls through an interrupt
like this:

```
public _intern IC_BSF I64 Bsf(I64 bit_field_val);
```

`IC_BSF` is `0x7E` in `Compiler/CompilerA.HH`, so once the preprocessor has run the
declaration reads `_intern 0x7E I64 Bsf(...)`. The parser knew `_intern` as a flag
word, but only when a name or a type came right after it. A number sent it back to
the expression parser, which read `_intern` as a name it could not resolve and the
interrupt number as a statement of its own. `holycpp build Kernel/KernelB.HH`
reported the name and emitted the number into `__toplevel`:

```
  mov rax, 0
  mov rax, 126
```

Sixty declarations in that one header carry the shape, and one of them lost its
function altogether: `public _intern IC_GS CCPU *Gs(...)` read `CCPU *Gs()` as a
multiplication.

The fix is two small things in `parser.rs`. `is_func_flag` names the five flag
words once (`interrupt`, `argpop`, `_intern`, `_RET`, `noreg`), and
`flag_number_then_type` recognises a flag, a number and then a type in both places
that decide whether a statement is a declaration (`looks_like_decl` and
`skip_modifiers`).

The number is kept. `skip_modifiers` returns it and `parse_declarators` carries it
onto the declaration as `Function.interrupt_number: Option<i64>`, so a routine
declared this way says which number it is filed under. Nothing in the front end
reads the field, and the corpus numbers below are the same with and without it
(files mode 507/496/496/387, project mode 13240 items, 41 semantic errors, 975
backend refusals, before and after).

What a call to such a routine compiles to is an open question, and the backend
does not answer it yet: a call stays a plain `call` by name. The corpus does not
settle it either. `Compiler/OptPass012.HC:912` treats `IC_BSF` as one of the
compiler's own opcodes, folded when the argument is a constant
(`if (tmpi1->ic_code==IC_IMM_I64) tmpi1->ic_data=Bsf(tmpi1->ic_data);` and the
`CALL_START`/`CALL_END` around it set to NOP), which says the number is an identity
the intermediate code carries, not that the emitted call is an `int` instruction.
Until that convention is measured, emitting `int 0xNN` would be a guess, so the
field is recorded for later and read by nobody.

Measured, same commit (`fb057c8`) before and after, one binary built from each:

```
holycpp build Kernel/KernelB.HH         before      after
  unknown name _intern (printed)          20           0
  exit status                              1           0
  assembler lines                        297         171

holycpp files .                         before      after
  compiled to assembly                   386         387
  backend: unknown name _intern x120     120           0
  backend: concatenated text x18          18          16
  files that fail to build               110         109

holycpp project .                       before      after
  items                                13478       13240
  functions                             8318        8320
  members                              87549       87678
  unresolved names                      2225        1976
  semantic errors                         41          41
  backend refusals                      1097         975
```

The printed error count is a cap, not a total: `main.rs` prints
`errors.iter().take(20)`, so those twenty lines were the visible part of sixty-three
misparsed declarations. The honest count of what changed is the item count. With the
per-file item list printed for both binaries, exactly two files move:
`Kernel/KernelB.HH` 331 → 212 items and `StartOS.HC` (which includes it) 2797 →
2678, and 212 is what that header parses to with its macros unexpanded, which is the
shape the file should have had all along. One function comes back, `Gs`. In `files`
mode exactly one file flips from failing to building, `./Kernel/KernelB.HH`, and no
file starts failing. No semantic error appears and none goes away.

`cargo test`: 253 before, 257 after. The two new ones that cover the declaration
(`a_function_flag_carries_an_interrupt_number`,
`a_function_flag_number_and_a_pointer_return_type`) fail on `fb057c8`; the third
(`a_function_without_an_interrupt_number_records_none`) pins the empty case.

## 2027-01-02 (second step): a flag between two modifiers

`Kernel/KernelC.HH:17` declares

```
public argpop extern I64 CallStkGrow(I64 stk_size_threshold,I64 stk_size,
	/*argpop*/I64 (*fp_addr)(...),...);
```

which puts the function flag between two keyword modifiers. `skip_modifiers` ran two
passes: one for `public`/`extern`/`static`/`const`, then one for the flags, so after
`public` the flag `argpop` sat in front of `extern` and the flag pass did not
recognise it. It stayed where it was and was read as the return type, `argpop`
reached the backend as a name, and the declaration fell apart into statements.

One loop now consumes both classes (`is_modifier` names the four keywords), and
`looks_like_decl` accepts a modifier after a flag word for the same reason. The shape
is rare: one declaration in the corpus.

Measured, same commit (`41bf4c9`), one binary built from each:

```
holycpp files .                     before   after
  compiled to assembly                387      388
holycpp build Kernel/KernelC.HH       refused  clean

holycpp project .                   before   after
  items                              13240    13238
  unresolved names                    1976     1974
  backend refusals                     975      973
  semantic errors                       41       41
```

The one file that flips is `Kernel/KernelC.HH`, and nothing starts failing. `cargo
test`: 261 before, 262 after, and the new test
(`a_function_flag_can_sit_between_modifiers`) fails on `41bf4c9`.

## 2027-01-02 (third step): the nearest directory, not just the same one

`class_for`, `global_for` and `function_for` resolved a name to the definition in the
same file, else one in the same directory, else the last definition. That is one
directory short. An app keeps its shared globals in the app directory and its pieces
in subdirectories, so `Apps/ToTheFront/AIs/Human.HC` uses the `Unit` written in
`Apps/ToTheFront/TTFGlbls.HC`, which is its parent directory. The same-directory rule
missed it and fell through to the last definition, `Demo/Games/TreeCheckers.HC`'s
`Unit`, which has eight fields instead of twenty, so every `u->row`, `u->col`,
`u->life`, `u->range`, `u->fired`, `u->vis`, `u->indirect_fire` and
`u->remaining_movement` was reported missing. The same rule decided arity:
`UnitFind(I64 row,I64 col)` is in `Apps/ToTheFront/TTFLib.HC` and a three-argument
`UnitFind` is in `Demo/Games/TreeCheckers.HC`, so four calls in `AIs/Human.HC` were
reported as taking 3 to 3 arguments when 2 were given.

One helper now answers it for all three: `distance_from(file)` counts directories up
from the using file (0 for the file itself, 1 for its directory, 2 for the parent,
and so on), and the nearest wins, with the last definition breaking ties.

Measured, project mode, the tree at `fba6e1e`:

```
                          before   after
semantic errors               41       4
  Unit has no field ...       36       0
  UnitFind takes 3 ...         4       0
  U32 has no field font        4       4
unresolved names            1974    1974
backend refusals             973     973
items                      13238   13238
```

`holycpp files .` does not move (507 read / 496 parsed / 496 type-checked / 388
compiled): a single file built alone has no other directories to look up. The four
`U32 has no field font` errors are a different question: `Demo/Games/CharDemo.HC`
means the kernel's `CTextGlbls text` while `Demo/Games/Maze.HC` declares
`U32 text[TEXT_ROWS][TEXT_COLS]` beside it, so the nearer global is the wrong one.
That needs a rule the corpus has to settle, not a guess.

`cargo test`: 261 before, 263 after, and both new tests
(`a_class_in_a_parent_directory_is_the_one_a_subdirectory_means`,
`a_function_in_a_parent_directory_sets_the_arity_a_subdirectory_calls_with`) fail on
`78f90e1`.

## 2027-01-02 (fourth step): the kernel's globals are in every program

The last four semantic errors were `U32 has no field font`, all from
`Demo/Games/CharDemo.HC:39` (`U8 *old_font=text.font;`). The corpus settles what
`text` means there. `CharDemo.HC` has no `#include` at all, and it uses `text.font`,
`gr.*` and `Fs->*` because a TempleOS program is compiled inside the running system,
against the kernel's symbol table; `Kernel/KGlbls.HC:30` declares
`CTextGlbls text;`. `Demo/Games/Maze.HC:5` declares
`U32 text[TEXT_ROWS][TEXT_COLS];` in the same directory as `CharDemo.HC`, and the
nearest-directory rule preferred it. That `U32` is the kernel's own byte-wise union
(`Kernel/KernelA.HH:79`), so the access was checked against a union of bytes and
`font` was reported missing.

The rule now prefers, after the file's own definition, a global declared under
`Kernel/`. The kernel's globals are the one set every program has, so a neighbouring
program's global of the same name cannot shadow them. `StartOS.HC` is deliberately
not treated as shared: it includes the build scripts (`Adam/MakeAdam`, `~/MakeHome`)
along with the kernel headers, so its items are not all kernel items.

Measured, project mode, the tree at `d55321c`:

```
                          before   after
semantic errors                4       0
unresolved names            1974    1974
backend refusals             973     973
items                      13238   13238
```

`holycpp files .` does not move (507 read / 496 parsed / 496 type-checked / 388
compiled). `cargo test`: 268 before, 269 after, and the new test
(`a_kernel_global_is_seen_by_a_file_that_includes_nothing`) fails on `d55321c` with
exactly the corpus's message.

## 2027-01-02 (fifth step): the unresolved names, listed

`holycpp project` printed one number for the names nobody defined. A number cannot say
whether the front end dropped a definition or the definition is simply not in the 507
files of the mirror, so `HOLYC_DEBUG_UNRESOLVED=1` now prints every name with its
count, most frequent first (`Stats.unresolved`, filled where the counter was).

The first run answered one question and raised another. 1974 uses over 90 distinct
names, and the top name was `offset` at 547. `offset` is HolyC's field-offset builtin
(`offset(CDocBin.end)` in `Adam/DolDoc/DocFile.HC:13`), and its argument names a class
and a field, not a value: the checker counted both `offset` and the class name as names
nobody defined. The backend already answered it, the field offset was in the emitted
code, so only the checker was in the dark. `field_offset_call` now answers
`offset(CFoo.bar)` with `I64`, checks that the field exists (through the parents), and
leaves every other shape to the ordinary call check.

Measured, project mode, the tree at `5ccc509`:

```
                       before   after
unresolved names         1974     1427
distinct names             90       89
calls checked           49448    49995
semantic errors             0        0
```

`holycpp files .` does not move (507 read / 496 parsed / 496 type-checked / 388
compiled). What the remaining 1427 uses are, classified against the corpus itself:

```
  uses  what
   669  bare x86 mnemonics used as statements: POPFD 204, CLI 199, PUSHFD 173,
        PAUSE 83, CLD 4, STI 3, WBINVD 2, STC 1. Assembly in a HolyC body, not
        names.
   487  names with no definition anywhere in the mirror: TEXT_COLS 215,
        TEXT_ROWS 150, CIRCLE_RAD 32, dc2 16, TOS_DBG_DISTRO 9, BORDER_X 7,
        BORDER_Y 6, TOS_HDS 6, and the tail.
   262  names the corpus does define, as assembly labels: BDVD_START 36,
        SYS_RAM_REBOOT 15, BDVD_BLK_CNT 12, BHD_CODE 10, BMHD2_START 10, and the
        rest. The parser does not turn `NAME::` into a symbol, so a `JMP NAME`
        or an address difference sees an unknown name.
     9  macros defined in a file the user does not include: CFG_DBG_DISTRO 5,
        DYING_JIFFIES 2, TOS_CFG 1, TOS_DVD_DBG_CFG 1. That is the documented
        sharing policy: only literal-valued macros travel the tree.
```

So the front end is not dropping names: 1156 of the 1427 uses are assembly or
definitions the mirror does not have.

The 262 label uses are a real gap, and they stay one on purpose. Decided 2027-01-02:
`NAME::` does not become a symbol. An assembly label is an address inside a blob the
backend does not compile at all (26 of the 109 files that fail to build fail on "asm is
not supported by the backend yet"), so making the label a symbol would move a number
and change nothing a program can do. What it would take, when asm lands, is a label
that carries its offset inside the block and a symbol the assembler can resolve; that
work belongs with the asm support, not before it.

`cargo test`: 271 before, 274 after.

## 2027-01-02 (sixth step): a `$...$` line is markup, not code

`holycpp files` said 507 files read and 496 parsed, and the eleven it left were the
`#exe` refusals. The backend's own count of "this member access needs a type the backend
cannot resolve yet" was 81 uses over 15 files, and the bases it could not type were three
names: `DocPut` 19, `dc2` 8, `background` 1. `DocPut` is declared nowhere in the mirror
(the `Adam/AdamA.HH` that declares it is not here), but `background` is: `CDC
*background;` in `Demo/Games/Stadium.HC:10`, in the same file that uses it.

That line sits under a `$...$` line of its own:

```
$SP,"<1>",BI=1$
CDC *background;
```

A `$...$` command is documentation markup for the editor, and the lexer keeps it as one
token on purpose (a command that touches a name is joined into the name instead). The
parser then read the token as the start of an expression, and HolyC has no newline
terminator, so `$SP,...$` followed by `CDC *background;` read as one print statement with
a concatenated text: the declaration vanished and `background` was an unknown name
everywhere below it. `parse_item` now consumes a DolDoc token and produces nothing.

Measured, the tree at `94f457e`:

```
                              before   after
holycpp files . compiled          388     391
  member access needs a type       81      72
  concatenated text                16      13
holycpp project .
  items                         13238   13118
  globals                        1509    1512
  members checked               87678   87687
  unresolved names               1427    1406
  backend refusals                973     949
  semantic errors                   0       0
```

`cargo test`: 274 before, 275 after, and the new test
(`a_dolldoc_line_of_its_own_is_markup_and_not_code`) fails on `94f457e`.

The same shape inside a body was fixed with it, and that half is not measured because
the corpus does not have it: no file puts a `$...$` line of its own inside a function.
A minimal case shows it would fail the same way, and only with a name-typed declaration
behind the command (`CDC *p;` glues, `I64 x;` does not, because a keyword stops the
expression parser by itself). `parse_stmt` consumes the token now, and the corpus
numbers are unchanged: 391 compiled, 13118 items, 1406 unresolved names, 949 refusals,
0 semantic errors, before and after.

Two things were tried here and dropped. Giving every file's prelude the five kernel
headers `StartOS.HC` includes (`Kernel/KernelA.HH`, `KernelB.HH`, `KernelC.HH`,
`Compiler/CompilerA.HH`, `CompilerB.HH`), on the argument that a TempleOS program
compiles against the running kernel, measured *exactly* neutral: 391 compiled, 13118
items, 1406 unresolved names and 949 refusals with it and without it. It is not in the
tree, because 1177 extra items in every file's prelude for no measured gain is a cost
with no receipt. `HOLYC_DEBUG_EXE` stayed: it is what showed that the eleven unparsed
files are all `#exe` refusals (8 `if`, 6 `Option`, 6 `Cd`, 3 `kernel_cfg`, 1 `(`), every
one of them an answer that depends on the running machine.

## 2027-01-02 (seventh step): the assembler agrees with the number

`HOLYC_ASM_DIR` writes every compiled file's assembler out, so "391 compiled to
assembly" can be checked instead of trusted. It could not be used as it stood: the tree
walk names files `./Kernel/KernelA.HH`, the output name kept the leading dot, and every
file it wrote was hidden, so `ls` and a shell glob saw none of them. The name is stripped
of `./` now.

Measured, the tree at `8bbc199`:

```
holycpp files .                     391 compiled to assembly
HOLYC_ASM_DIR=/tmp/asm3 ...         391 files written
as -o /dev/null on each             391 assembled, 0 rejected
```

Every assembler file the compiler emits is one GNU `as` accepts. That says nothing about
whether the code does the right thing, only that the backend's output is assembler and
not a plausible-looking string.

## 2027-01-02 (eighth step): `sizeof` takes the declaration keyword

`sizeof(union V)` did not parse: "expected an expression, found union". `sizeof(V)`
worked, which is why the gap stayed quiet. The type argument is recognised by a builtin
type keyword, a name, or a name with a star after it, and `union`, `class` or `enum` in
front of the name matched none of those, so the paren was read as an expression and the
parser stopped on the keyword. The keyword is accepted and skipped now, and the type is
the one behind it.

The corpus uses neither `sizeof(union ...)` nor `sizeof(class ...)` anywhere, so nothing
moves: 391 compiled, 13118 items, 1406 unresolved names, 949 refusals, 0 semantic
errors, before and after. This closes a latent gap rather than a measured one, and it is
written down as such.

## 2027-01-02 (ninth step): a class whose parent class is not in the compilation

Twelve files failed the type check in corpus mode, all with the same shape:
`MyMass has no field next`, `MySpring has no field end1`. `class MyMass:CMass` is
`Apps/Span/Span.HH:9`; `CMass` lives in a kernel header that file does not include.
The field walk followed the inheritance chain, stopped at the parent it could not
find, and then reported the field as missing. TempleOS compiles with the kernel
loaded, so `next` is there and the file is right.

The walk now says why it stopped. A parent class that is not in this compilation
means the inherited field set is unknown, so the miss proves nothing: the field is
counted as an unresolved name (`MyMass.next`) the way every other name from a
header that was not included is counted, and the file is not failed.
`offset(Class.field)` follows the same rule. A field that the class and every one of
its known parents lack is still an error, and there is a test for each case.

Measured at `07f94fb`, both binaries built from it, corpus mode over the 507-file
mirror:

```
holycpp corpus <mirror>       before                    after
  type-checked                495/507, 12 failed        507/507, 0 failed
  unresolved names            88445                     89974
  compiled                    20/507, 475 refused       20/507, 487 refused
```

The unresolved count rises by 1529 because the misses that used to be errors are now
counted instead of dropped, and the refusal count rises by 12 because twelve more
files reach the backend at all. `holycpp project` is unchanged (13118 items, 1406
unresolved names, 4 semantic errors, 949 refusals, before and after): there the
kernel headers are included, the parents resolve, and the new branch never runs.
`holycpp files` is unchanged too (507 read, 496 parsed, 496 type-checked, 391
compiled), because its eleven unparsed files stop on `#exe` refusals, not on this.

The four semantic errors in project mode are the same four before and after this
step, all `U32 has no field font`, so they are not from it. They are the next thing
to name: the span is the class's definition, not the use, and no file in the mirror
has `class U32`, so the name `U32` is reaching `class_for` from somewhere the
collector should not have put it.

## 2027-01-02 (tenth step): the kernel's globals, however the tree is named

The four semantic errors left over from the ninth step were all `U32 has no field
font`, and they were an artefact of how the tree was named on the command line.
`holycpp project /path/to/TempleOSCD` reported 4, `holycpp project .` run from inside
the same tree reported 0.

The rule itself is right: the kernel's globals are in every program, because a
program compiles inside the running system, so `CTextGlbls text` in
`Kernel/KGlbls.HC` beats `U32 text[...]` in `Demo/Games/Maze.HC` for
`Demo/Games/CharDemo.HC`'s `text.font`. The test for "is this the kernel" was
`file.starts_with("Kernel/")`, which only matches a relative path. Handed an
absolute one, the rule switched itself off, the nearest-directory rule took over, the
neighbour's `U32` array won, and `text.font` became `U32 has no field font`. A
correct rule that turns itself off depending on how you typed the path is the shape
of bug this lane exists to catch.

The check is now a path component: any component named `Kernel`, relative or
absolute, prefixed or not.

Measured at `9f3c3c7` plus this change, same-commit binaries, the 507-file mirror:

```
holycpp project /abs/path/mirror     before            after
  semantic errors                    4                 0
  items, functions, globals          13118, 8320, 1512 unchanged
  unresolved names, refusals         1406, 949         unchanged
```

`holycpp project .` from inside the tree is 0 both before and after, which is what
makes this a fix and not a change of behaviour: the two spellings of the same tree now
agree. `holycpp files` and `holycpp corpus` do not move (496 type-checked, 391
compiled; 507/507, 0 failed).

One thing this does not fix, because it is the backend's file and not mine: in a
three-file reduction (`Kernel/KGlbls.HC` with `CTextGlbls text`, `Demo/Games/Maze.HC`
with `U32 text[4]`, `Demo/Games/CharDemo.HC` using `text.font`), codegen still refuses
with `U32 has no field font` after the semantic check is clean, so the backend picks
its own global for `text` and does not use the rule the checker uses. It does not show
up in the full mirror's top refusals, but it is there in the reduction and it belongs
to whoever owns `codegen.rs`.

## 2027-01-02 (eleventh step): a macro whose body is a compile-time block

`holycpp project` reported one file that failed to read or parse, and it had been
there for a while: `Demo/Directives.HC: 3:17: expected an expression, found "#"`.
The line is `"Date\t:%s\n",__DATE__;`. `Kernel/KernelA.HH:2035` writes

```
#define __DATE__ #exe{StreamPrint("\"%D\"",Now);}
```

which is a macro whose body is a compile-time block, not a value. `holycpp files`
runs `#exe` blocks after expansion, so there the paste is right: the block runs at
the use site and prints the date. `project` parses the tree as one program and never
runs one, so the paste left a `#` where an expression belongs.

It is shared from two places, and both needed the same rule. `select_shared` decides
which names are constants for the whole tree, and `shared_per_dir` adds the names a
file's own directory (or one above it) defines. The second one is where it survived
the first fix: a define is recorded against the directory of every file that
*includes* the header that writes it, so `__DATE__` arrived under `Demo` even though
the kernel writes it. Both now take `runs_exe` and keep a compile-time body only
where the pipeline runs `#exe` afterwards. Where it does not, the name stays
unresolved and counted, which is what it honestly is in a pipeline that cannot
answer it.

Measured at `bbf7284` plus this change, same-commit binaries, the 507-file mirror:

```
holycpp project <mirror>       before              after
  files failed to read/parse   1                   0
  items                        13118               13120
  functions                    8320                8321
  unresolved names             1406                1411
  backend refusals             949                 951
```

The two items are `Directives.HC`'s function and its trailing `Directives;` decl,
which were missing from the merged program while the file failed. The five extra
unresolved names are that file's `__CMD_LINE__`, `__DATE__`, `__FILE__`, `__LINE__`
and `__TIME__`, one use each: names this pipeline cannot answer, counted rather than
guessed. Absolute
and relative spellings of the tree now agree exactly. `holycpp files` (496
type-checked, 391 compiled) and `holycpp corpus` (507/507, 0 failed) do not move.

There is a test: `tests/prelude.rs` builds the two-file tree and asserts the report's
failed-file count is zero.

## 2027-01-02 (twelfth step): the same tree, named two ways, must give the same numbers

Two rules in this tree depended on how the path was spelled and both failed
silently: the kernel-global rule matched only a relative path (tenth step), and the
sharing of a macro whose body is a `#exe` block survived in the per-directory map
(eleventh step). Neither showed an error; both showed a *different number* from the
same tree. A test now says the two spellings agree: `tests/prelude.rs` runs
`project` on a small tree twice, once with the absolute path and once from inside it
with `.`, and compares the summary lines. Checked that it can fail: with the old
`starts_with("Kernel/")` put back, it fails on `0 members` against `1 members`.

The same run classified what is still unresolved in the whole-tree program. 1411
uses over 92 distinct names, and every one of them is honest:

```
18  DefinePrint names whose argument is a runtime value
    TEXT_ROWS/TEXT_COLS are DefinePrint("...", "%d", text.rows) in Adam/Gr/GrGlbls.HC
68  asm-level names: bare mnemonics (CLI, POPFD, PAUSE, MOV, STC) and labels or
    data defined in .ASM files this front end does not read (BDVD_*, BHD_*,
    MEM_PML*, SYS_*)
 6  a #define, of which five are the __DATE__ family the eleventh step deliberately
    leaves unresolved in this pipeline, and TOS_DVD_DBG_CFG, whose body is
    CFG_DBG_DISTRO, a name the tree defines twice with different meanings
    (`#define CFG_DBG_DISTRO 9` in Kernel/KCfg.HC and a DefinePrint string in
    Demo/AcctExample/TOS/TOSCfg.HC), so it is not one value and is rightly not shared
```

Nothing in that list is a name the front end dropped. That is the useful part: the
unresolved count in `project` mode is now a measurement of what the *tree* cannot
answer statically, not of what the compiler missed.

## 2027-01-02 (thirteenth step): the corpus test asks the type checker too

The corpus test checked five committed files, and it checked them by parsing. A file
that parsed and then failed the type check still counted as handled: the number that
would have moved was in a measurement I ran by hand, not in `cargo test`.

`tests/corpus.rs` now has a second test that walks the whole `corpus/files`
directory - the five committed files and, when the sample has been fetched, the
ninety-four fetched ones - and requires each to parse *and* type-check with no
errors. Unresolved names stay allowed, because a file compiled on its own has no
headers; errors are not.

Measured on a clone with the sample fetched: 99 files parsed and type-checked, all
clean. Before, the suite covered 5 of them, at parse only.

## 2027-01-02 (fourteenth step): `Cd` in an `#exe` block moves the include base

`Kernel/Mem/MakeMem.HC` opens with `#exe {Cd(__DIR__);};`, includes the headers beside
it, then `#exe {Cd("..");};` and includes the kernel's. The compiler refused the file
on the `Cd`, and eleven other files refused the same way: a directory change is not a
value, and this pipeline splices includes before it runs `#exe`, so honouring it
looked like a restructure.

It is not, because the two halves can each do their part. The include pass walks a
file's lines in order, so it can carry the current directory and move it when it
sees a `Cd` it can name without running anything: `__DIR__` (the lexer has already
written it out as the file's own directory), `"."` and `".."`. The `#exe` runner then
accepts exactly those three as a no-op, under the same rule `PassTrace` is accepted
under: a no-op has to provably change no program semantics, and by the time it runs
the change has been made. `Cd("::/Demo")` names a directory neither half can work
out, so it is still refused, and the file still fails instead of being compiled
against the wrong includes. One function, `preprocess::cd_move`, decides which
arguments those are, so the two halves cannot drift apart.

Measured at `6f1819c` plus this change, same-commit binaries, the 507-file mirror:

```
holycpp files <mirror>        before              after
  parsed                      496                 498
  type-checked                496                 498
  compiled                    391                 391
  #exe refusals               24                  18
```

The two files are `Kernel/Mem/MakeMem.HC` and `Kernel/SerialDev/MakeSerialDev.HC`.
`Kernel/BlkDev/MakeBlkDev.HC` is not among them: its `Cd` is gone from the refusal
list, but it still stops on `if(...)` inside an `#exe` block, which is runtime
configuration. `holycpp project` (13120 items, 1411 unresolved names, 0 failed) and
`holycpp corpus` (507/507, 0 failed) do not move; compiled stays 391 because those
two files' refusals are in the backend, not the front end.

The limit, written down because it is a real one: the directory is tracked per file,
so a `Cd` inside an included header does not move the parent's includes. TempleOS
would move both, since the compiler has one working directory. Nothing in the corpus
does that; if one did, the includes after it would resolve as they did before.

## 2027-01-02 (fifteenth step): the compile-time refusals say what they are waiting for

`holycpp files` printed one "first compile-time failure" and a count of files left
unparsed. That says where the work starts and nothing about the mass: nine files stop
on a `#exe` block, and the question a reader has is whether they stop on nine
different things or on the same one.

The summary now tallies them by kind, the way the backend refusals are tallied:

```
507 files read, 498 parsed, 498 type-checked, 391 compiled to assembly
  compile-time: compile-time execution of `if` is not supported yet x8
  compile-time: compile-time execution of `Option` is not supported yet x6
  compile-time: compile-time expression `kernel_cfg` is not supported yet x3
  compile-time: compile-time expression `(` is not supported yet x1
```

Eighteen blocks over nine files, and every one of them needs something only the
running system has: `if (kernel_cfg->opts[CFG_DONT_PROBE])` and its relatives branch
on how the kernel was configured, `Option(...)` changes the compiler's own state, and
`Demo/DolDoc/DefineStr.HC`'s `StreamPrint` prints a value computed from `Now` and a
date parser. TempleOS compiles inside the running system, so it knows all three; a
compiler that is not inside it does not, and refusing is the truthful answer. Nothing
here is a parser gap.

No number moves: 498 type-checked, 391 compiled, before and after.

## 2027-01-02 (sixteenth step): the project's own examples, type-checked

The front end was measured against TempleOS and never against this project's own
HolyC. `holycpp files examples` said 129 read, 129 parsed, **119 type-checked**: ten
of the project's examples stopped at the checker, and each one was a real front-end
gap, not a bad example.

Three shapes, all in the call path:

* `F64 (*fp)(F64)=Twice;` then `fp(1.5)` - a call through a function pointer. The
  variable resolved as a plain global, so the call was reported as `fp is not a
  function`. The signature is part of the declarator and the parser already records
  it (`Program::fn_sig`), so the call now checks its arguments and answers the return
  type the pointer points at.
* The same call, when another file declares a global with that name. The call path
  asked the function table and the global table but never the body's own names, so a
  local was shadowed by a global from elsewhere. Locals come first now.
* `I64 Add(I64 a,I64 b=B,I64 c=2);` followed by the body's
  `I64 Add(I64 a,I64 b,I64 c)`: two declarations of one function that disagree about
  its defaults. The signature chosen was the last one, which had none, so `Add(0)`
  was a call with too few arguments. Defaults are a property of the function, so at
  the same distance the declaration that carries them answers the call.

Measured, same-commit binaries:

```
holycpp files examples     before              after
  type-checked             119                 129
  compiled                 119                 129
holycpp project <mirror>   before              after
  calls checked            49995               50001
  unresolved names         1411                1405
  backend refusals         951                 949
holycpp files <mirror>     498                 498   (unchanged)
```

All 129 examples now type-check *and* compile, which is the first time this lane has
had a number from the project's own code rather than from TempleOS. The six extra
calls in project mode are the pointer calls the checker used to skip, and the six
names that stop being unresolved are the same ones.

## 2027-01-02 (seventeenth step): a union tag named after a builtin is not a class

Chasing a strict argument-type check, the first measurement came back with 2848 hits
of the shape `I64 arg vs Bool param`, which is nonsense: those are the two most
convertible types in the language. The probe was wrong, and the reason it was wrong
is a real bug.

`class_for("I64")` answered `Some`. The classes came from `Kernel/KernelA.HH`, which
writes `U32i union U32 { ... };` for each width - a global variable of an anonymous
union whose *tag* reuses the builtin's name. The parser reads that tag as
`class U32`, so the tree ends up with classes named `I64`, `U32` and their siblings,
and every member access on a plain value of one of those types was checked against a
phantom class. That is what turned `text.font` on `Demo/Games/Maze.HC`'s
`U32 text[...]` into `U32 has no field font` in the tenth step: the wrong global was
one half of it, and this was the other.

A builtin type name is now never a class name. Measured at `06072cf` plus this
change, same-commit binaries:

```
holycpp project <mirror>     before              after
  members checked            87687               86035
  backend refusals           951                 945
  items, calls, unresolved   13120, 50001, 1405  unchanged
holycpp files <mirror>       391 compiled        392 compiled
holycpp files examples       130/130             130/130
```

The 1652 member checks that disappear were all against phantom classes; six backend
refusals disappear with them, and one file compiles that did not before.

The measurement that started this is still owed: with the phantom classes gone, a
strict argument-type check has to be measured again before it is worth writing, and
that is the next step.

## 2027-01-02 (eighteenth step): the strict argument-type check, measured and not built

The seventeenth step left one question open: now that builtin names are not classes,
is a strict argument-type check worth having? Measured first, as it should be.

`project` mode, the whole tree, counting three buckets - a class where another class
is expected, a class where a scalar is expected, a scalar where a class is expected:

```
strict argument types: 1964 class-vs-class, 2938 class-vs-scalar, 1312 scalar-vs-class
```

6214 hits, and the samples say what they are:

* `QueInit(CPlannedDrv -> CQue)`, `HashVal(CHashSrcSym -> CHash)`: TempleOS builds
  "inheritance" by putting one class first inside another and passing the outer
  pointer where the inner is expected. Enforcing the check would fail the kernel.
* `BlkRead(CDirEntry -> U8)`, `MemSet(CMasterBoot -> U8)`: a class pointer passed
  where `U8 *` is expected, which HolyC allows without a cast.

So the answer is no: the check would report real, working code as wrong. The counts
are now printed by `holycpp project` on every run, not as errors and not as a claim in
a document, so anyone can repeat the measurement and see the same three numbers. A
test pins the first bucket.

No other number moves: 13120 items, 50001 calls, 86035 members, 1405 unresolved names,
0 semantic errors, 945 backend refusals, `files` 498 type-checked and 392 compiled,
examples 130/130.

## 2027-01-02 (nineteenth step): the front end against an independent lexer and parser

The stdlib lane added two harnesses that compare this compiler against a HolyC
implementation written in HolyC++ itself: `stdlib/parse_check.py` (do the two parsers
count a file the same) with `parse_fuzz.py` (random programs, fixed seed) on top of
it, and `stdlib/corpus_check.py` (do the two *lexers* produce the same token stream).
This is the first time the front end has been measured against something other than
TempleOS's own source, so it is worth a record.

Parser counts, random programs nobody chose:

```
stdlib/parse_fuzz.py                        20 of 20 agree
stdlib/parse_fuzz.py --files 40 --statements 14   40 of 40 agree
```

Token streams, real files:

```
stdlib/corpus_check.py over the mirror's ASCII files
  81 files token-for-token identical
  23 files differ, in four shapes, none of them a bug:
     9  __DIR__      this lexer writes the file's directory out; the stdlib lexer
                     keeps the name
     7  ::           this lexer has one token for TempleOS's `::/` root prefix
     5  string       the harness's own escape encoding: this lexer keeps `\n` in a
                     string token, the harness unescapes one side and not the other
     2  $...$        a DolDoc markup line is one token here, several there
```

Two limits of the harness, so the number is not read as more than it is: it stops at
a NUL byte, so it reached 104 of the 405 ASCII files before giving up, and 102 of the
507 corpus files are CP437 and cannot be embedded at all. Neither limit is in the
compiler.

None of the four shapes is a wrong answer, and the two that are real design choices
(`__DIR__` and `::`) are the ones this lane would have to change to make the streams
identical. They are not worth changing: both are what the include resolver and the
`#exe` runner already rely on, and the disagreement is with a lexer written to a
different purpose, not with TempleOS.

## 2027-01-02 (twentieth step): the CP437 table, checked against the code page

102 of the 507 corpus files are not ASCII, and the stdlib differential harness cannot
embed them, so the only thing standing between those files and a wrong parse is the
decoder's table. It is 256 hand-written characters, and a single wrong glyph is
silent: it changes what a string literal in a game says.

Checked against the code page itself rather than against a second reading of the same
list: Python's `cp437` codec decodes all 256 bytes, and every entry matches.

```
bytes compared: 256, differences: 0
```

The fallback is unambiguous in the corpus, which is the other half of the question: a
file that is *valid* UTF-8 but actually CP437 would be decoded as UTF-8 and come out
wrong without a word. None of the 102 non-ASCII files is valid UTF-8, so every one of
them takes the CP437 path.

The table is pinned by a test that compares all 256 entries against the code page's
own values. Checked that it can fail: with one entry changed, it fails and names the
byte.

## 2027-01-02 (twenty-first step): a typedef this parser cannot read now says so

`typedef F64 (*Fp)(F64);` puts the name inside a declarator, and the typedef path
only reads `typedef <type> <name>;`. It fell through to the directive fallback and the
typedef was dropped: no symbol, no signature, and every use of `Fp` below it read as
an unknown name. Silent, and the kind of silence this lane exists to remove.

Nothing in the corpus or the examples writes one - zero `typedef ... (*` in 507
TempleOS files - so this is a latent gap, and the honest thing at this size is a
refusal rather than a half-fix: sharing the declarator path with typedefs is a change
to the code that parses every declaration in the corpus, and it is not worth doing at
the end of a session with no test to catch a regression in it.

The refusal names the shape:

```
typedef F64 (*Fp)(F64);  ->  1:13: a typedef of a parenthesised declarator is not supported yet
```

Measured at `039c08d` with and without the change, same-commit binaries: `files` 498
type-checked and 393 compiled, `project` 13120 items with 0 files failed, 942 backend
refusals, both ways. Nothing moves, because nothing in the tree writes the shape. Two
tests pin it: one that the refusal is reported, one that a plain typedef still is one.

## 2027-01-02 (twenty-second step): the typedef gap closed instead of refused

The twenty-first step refused `typedef F64 (*Fp)(F64);` because the typedef path only
read `typedef <type> <name>;` and dropping it silently was worse than refusing it. The
refusal was the honest stop, not the answer; this is the answer.

The shape is the one a declaration already reads: a name inside parens, a star before
it, the signature after the closing paren. The typedef path now reads it and keeps
what a later call needs:

* the type is the pointer, with the declarator's span, so a variable of the typedef'd
  name finds its signature the way a directly declared pointer does;
* the parameter list goes into the program's function-pointer table;
* `typedef I64 (*Row)[4];` is read too, and is a pointer to a row, not a function
  pointer: the brackets after the parens belong to the pointee, so there is no
  signature to record.

The checker needed one thing as well: a variable declared `Fp fp` has the typedef's
*name* as its type, so the call path looks the signature up through the typedef before
giving up with "not a function".

Measured at `35be0f2` plus this change, same-commit binaries:

```
holycpp files <mirror>     498 type-checked, 393 compiled   (unchanged)
holycpp files examples     130/130                          (unchanged)
holycpp project <mirror>   13120 items, 0 failed, 942 refusals (unchanged)
typedef F64 (*Fp)(F64); Fp fp=Twice; fp(1.5);   1 call checked, 0 errors, 0 unresolved
```

Nothing in the corpus or the examples writes the shape, so no number moves: this is a
latent gap closed, and it is written down as one. Tests cover the typedef surviving as
a typedef, the row-pointer case, a call through it, and its arity.

## How a number is measured here

Two rules, both learned the hard way:

* Compare binaries built from the same commit. A delta between a binary from 21:18
  and one from 21:59 is not a delta: the backend landed a change in between and I
  read it as my own 31-file regression.
* Say which mode a count came from. `holycpp files` aggregates every per-file
  backend refusal; `holycpp build <file>` prints the first and exits non-zero, so a
  file can look converted in one and not the other.
