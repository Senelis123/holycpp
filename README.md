# HolyC++

A modern HolyC. The language of TempleOS stays the base; the compiler and the
toolchain are new, and the target is the software where memory and tick time decide
everything: Minecraft servers, clients, mods and launchers.

**Status: phase 1.** The compiler front end runs: source decoding, tokens, lexer, parser,
and a conformance command that reads the TempleOS corpus and turns it into a syntax tree. The measurement harness that every
later claim about speed has to pass through is in place and measured against C and Go.

## Why a new compiler and not a new language

HolyC already has what most languages spend years adding: everything is compiled and
executed at once, so there is no build step, no linker and no difference between a
script and a program. TempleOS code compiles unchanged, and that corpus is the honesty
check: if the old code stops compiling, the compiler is wrong.

What HolyC lacks, and what this project adds: a real memory model (ownership and
borrowing, memory safety by default, a garbage collector you can switch off),
deterministic math that matches Java bit for bit so Minecraft parity is possible, and
a toolchain that runs on Windows, Linux, macOS, Android and iOS instead of one 64-bit PC.

## What is here

`compiler/` is the HolyC++ compiler, started 2026-12-30. Phase 1 is the front end:
source decoding, the token set, the lexer, the parser, the semantic pass and a first
x86-64 backend, with 243 tests.
`holycpp lex <file>` prints one token per line with its position; `holycpp parse <file>`
prints the item, function and statement counts, so a file that parses to nothing is
visible instead of silent; `holycpp check <file>` runs the semantic pass and prints how
much of the file it could actually see.

The backend emits x86-64 assembler for a first subset: I64 and U8 arithmetic,
comparisons, locals, arrays, parameters, calls between functions in the same file,
if/else, while and for, return, string literals as addresses in read-only data, `sizeof`,
`NULL`, reads and writes through an index, structs with a real layout (field offsets from
the platform's alignment rules, `p->field` and `s.field` as values and as assignment
targets, `&` and `*`), `switch` with `break`, calls with more than six arguments (the
platform passes the extras on the stack), and F64 arithmetic and comparisons. A float
travels in a general register as its bit pattern and moves into the vector registers for
the arithmetic: one expression model instead of two, at the cost of a move per operation. Everything else is refused with the line it came from, because a
backend that silently miscompiles is worse than one that says "not yet". `holycpp build`
prints the assembler, and the end-to-end check is one command:

```sh
cargo run -- build ../examples/fib.HC > /tmp/fib.s
gcc -no-pie /tmp/fib.s -o /tmp/fib && /tmp/fib; echo "exit $?"
```

`examples/fib.HC` is a recursive Fibonacci plus a loop that sums the first ten terms, and
the binary exits with 88, which is the right answer. `examples/arrays.HC` fills a local
array in a loop, passes it to a function that takes a pointer, and sums through it: the
binary exits with 30. `examples/structs.HC` builds a two-field struct, takes its address,
edits a field through the pointer and sums the fields: the binary exits with 43.
A float argument now goes where the C ABI puts it. `F64` and `F32` are passed in
`xmm0..xmm7` and returned in `xmm0`, counted apart from the integer registers, and a float past
`xmm7` goes on the stack without ever falling back to an integer one. Before this every argument
went into `rdi..r9`, which is self-consistent and invisible inside one program - but a function
compiled by gcc read its `%f` argument out of a register that never held it. Measured by linking
a HolyC program against gcc-compiled C, same shapes on both sides: `dmix(2,1.5)` answered
`5.000000` in both, `add3(1,2,3)` and `takeint(77)` were right before and after, and after the
change every shape that carries a scalar float answers what gcc answers. The corpus does not
move: 359 compiled, 2,932 refusals, 116/116 examples, 573 probes.

A class with a float field is now split the way C splits it: one word per register file.
`class CS{I64 a; F64 b;};` is an INTEGER eightbyte and an SSE eightbyte, so `CS` arrives as
`rdi` plus `xmm0`, comes back the same way, and `class SI{F64 a; I64 b;};` the other way round.
The classification walks the class layout eightbyte by eightbyte - a word whose fields are all
floats goes in a vector register, a word with anything else in it in an integer one - on the
caller side, the callee side, the return, and the stack spill. Measured against gcc by linking
the two together, same program on both sides: `sumcs(mkcs(4,7.5))` answers 11, `mksi`/`sumsi`
answers 3.5, `mkss`/`sumss` answers 3.75, `mkii`/`sumii` answers 7, and the earlier probe's
`dmix(2,1.5)` and `add3(1,2,3)` still answer what gcc answers. Before this the same probe
answered 9 for 11 - and it answered 11 by luck whenever `xmm0` happened to hold the right
number, which is how its first version looked like a pass. The two register files run out
independently, which is a second silent failure this probe set caught: seven integer arguments
put the seventh on the stack, and the doubles that follow still go in `xmm0` and `xmm1` - the
first version pushed everything onto the stack once the integer registers were gone and
`mix(1,2,3,4,5,6,7,1.5,2.5)` answered 28 where gcc answers 293. The wider set that pins all of
this against gcc: a twenty-four byte class passed and returned through memory, a sixteen byte
class holding a pointer, a class whose first field is a `U8[3]` and whose second is an `F64`,
nine doubles in one call (the ninth past `xmm7` on the stack), a varargs print with nine
doubles, and the seven-integer-plus-two-double mix. Every one answers what gcc answers. The
corpus does not move: 359 compiled, 2,932 refusals, 116/116 examples, 573 probes.

`examples/switch.HC` classifies numbers through a switch and sums the answers: the binary
exits with 159. `examples/floats.HC` halves a float, compares it, adds to it and casts the
result to an integer: the binary exits with 80. `examples/hello.HC` prints through HolyC's
print statement, `"HolyC++ says %d\n",a+b;`, and the program prints `HolyC++ says 42` and
exits with 42. Printing bridges to the host's own printf, which has the same calling shape;
that is a bridge for the C-ABI host, not a claim to be TempleOS's screen. Those are the first HolyC programs this project compiles to
something that runs.

Printing a float printed `0.000000` for as long as this project has printed anything: the
print statement pushed every argument into the integer registers, so a double reached printf
in `rsi` while printf read its `%f` out of `xmm0`. `"%f\n",1.5;` prints `1.500000` now. Each
argument is placed by its type - a float into the next vector register, everything else into
the next integer one - `al` holds the number of vectors used, a float past `xmm7` goes on the
stack the way C puts it there, and an odd number of stack arguments gets eight bytes of
padding so `rsp` stays 16-byte aligned at the call. That padding was the second silent
failure in the same statement: `"%d %d %d %d %d %d %d %d\n",1,2,3,4,5,6,7,8;` segfaulted,
because printf reads a double with a 16-byte-aligned move. A probe of mixed, stacked and
past-`xmm7` arguments now prints exactly what gcc prints for the same program, and two
backend tests hold the shape.

HolyC's integer conversions are 64-bit and the host's are not: `%d` reads its argument as an
`I64` in TempleOS (`Kernel/StrPrint.HC`, `case 'd'`: `m=argv[cur_arg++]; if (m(I64)<0)`),
while printf reads a 32-bit `int`. The format went to the host untouched, so every 64-bit
value printed as its low half - a wrong number that looks plausible. `"%d\n",4294967296;`
printed `0`, `"%d\n",0x2492492492492492;` printed `-1840700270`, and `0xFFFFFFFFFFFFFFFF`
divided by 7 printed the low half of the right answer, which sent me looking for a division
bug that was not there. Each conversion is now given the length its argument has: `%d`, `%u`,
`%x` and `%X` on a 64-bit integer or a pointer become `%ld`, `%lu`, `%lx` and `%lX`, a narrower
argument keeps `%d`, a conversion the source already widened is left alone, and a format
computed at run time keeps the width it was given. Three probes compare printed lines with
gcc: casting negative floats to every integer width, signed and unsigned division and
remainder, shifts by 63, and printing past 2^32 agree line for line - their disagreements
were all this one truncation. The C twin in `scripts/diffgen.py` widens its own format the
same way, because its `%d` on a `long` printed the same low half; 600 programs, seed 120000,
agree again. A backend test holds the widening, the narrow case and the already-widened one.

A conditional that yields a class lost the class's second word. `t = c ? a : b;` for a class
of two `I64` fields answered 10 where C answers 12, `sum(c?a:b)` answered 4202540, and
`sumb(c?p:q)` for a twenty-four byte class segfaulted: each branch was evaluated as one
value and only the first word reached the consumer. A branch now produces what the consumer
reads - both words for a class of nine to sixteen bytes, the address for one of more than
sixteen - and an argument of that type counts as the two registers the C ABI gives it.
`return c ? a : b;` was refused as "not a variable" and now hands the two words back the way
a call's result does. Four probes compare with gcc on assignment, a declaration initialiser,
a call argument, a return, a nested conditional, a twenty-four byte class and a one-word
class: same answers, and three backend tests hold the shape. A class value that has no
address of its own - a call's result, or a conditional's - is also spilled into a temporary
when a field or an element is what is needed: `v[0] = c ? a : b;` and `(c?a:b).x` used to stop
with "this class value needs a variable, a field, an element or a call that returns one", and
a fifth probe now agrees with gcc on both.

A cast to a narrow integer cut the value only when it came from an integer. `(U8)(-2.9)` kept
the whole -2 where the same cast of an integer gives 254, and `(U32)(-2.9)` answered -2 where
gcc answers 4294967294: the float-to-integer arm of the cast emitted the conversion and
nothing after it. Both arms now cut to the target width the same way, and a backend test
holds the three widths.

A `...` function's extra arguments are eight-byte words, and a class is one only when it is
exactly eight bytes: the kernel hands `CDate` (`{U32 time; I32 date;}`, eight bytes) to
`Print` all the time, and that is the value's own bits in one word. A wider class has no word
to pass - `F(1,p)` for a two-word class wrote the first word, left the second to whatever
followed it, and `argv[1]` read past the array and answered a number that looked like the
argument - so a class that is not eight bytes through a `...` list is refused, and the mirror
keeps its 391 files because every class it passes that way is `CDate`.

A conditional with a float on one side and an integer on the other was neither: its type came
from the first branch alone, so `c ? 1 : 2.5` reached the caller as an integer and the double's
bits printed as 4612811918334230528.000000, while `c ? 2.5 : 1` printed the integer 1 as a
double's bits - 0.000000. A float on either side now makes the conditional a float and converts
the other branch, and a probe of six such shapes plus float division, unsigned loop counts and
comparisons against 2^64-1 agrees with gcc line for line.

A call through a dereferenced function pointer loaded twice. `(*f.fp)(4)`, where `fp` is a
field of type `I64 (*)(I64)`, read the field and then read the first eight bytes of the
function's own code as an address and called that: the program segfaulted. `(*fp)(x)` is
`fp(x)` when `fp` is a function pointer - dereferencing it gives the function, and a function's
value is its address - while `(*pp)(x)` for a pointer to a function pointer still has to load,
because `*pp` is the pointer itself. The depth of the callee's inner type tells the two apart,
and the three shapes plus a pointer held in a class field agree with gcc now.

A chain of class assignments handed on the wrong thing. `c = d = e = mk(5,6);` copies into
`e`, then `d`, then `c`, and each step's own value is the class that was assigned - but the
copy path left `rax` holding the address of its temporary, so `c` received that address's
bytes and the chain broke. The copy now ends with the value in `rax:rdx` the way the other
assignment paths already did, and a probe of the chain, `*p = *q` on class pointers, a
pointer to a field, and shifts by a `U8` field agrees with gcc line for line.

An element of a two-dimensional array that is itself an array is a row, and a row is its own
address. `P g[2][3]; P *row = g[1];` loaded the first field of `g[1][0]` as if it were a
pointer, so `row[2].y` read through 0 and segfaulted; the element's own dimensions are what
tell a row from a plain element, which is a load. The probe walks the grid by row pointer, by
stride and through `&g[0][0]`, and agrees with gcc.

The generator carries two more shapes so the two class fixes stay covered: a conditional that
yields a class, read both as a variable and as a field of the conditional, and a chain
`cc = cd = ce = mk(...)`. 600 programs at seed 120000 agree again.

A field read on the result of a call made through a field had no type at all. `f.fp(q).x`,
where `fp` is a field of type `P (*fp)(P)`, was refused as "this member access needs a type
the backend cannot resolve yet", because the return type was only looked up when the callee
was a name. The callee's own type gives it: a pointer to a function returns the pointer's
target. The same lookup had to leave `(*fp)(x)` alone - the deref has already left the
function's return type, and stripping it again read the `CDocEntry *` of
`doc=(*fp_doc_put)(Fs)` in `Kernel/StrB.HC` as the class itself, which turned a working file
into "a class of more than sixteen bytes cannot be assigned to a smaller target". Both shapes
are in a backend test, and the mirror keeps its 391 files.

A dereferenced class pointer is a class argument like any other. `sum(*(pv+2))`, where `pv`
is a `P *`, passed one word of the two-word class, so the callee read its second field out of
whatever `rsi` held; a dereference counts as an lvalue in the argument list now, the way a
name, a field and an element already did. A probe of nested conditionals as call arguments
and a class array filled through a pointer agrees with gcc.

The generator carries two more: `fc0(*(dpv+1))`, a dereferenced class pointer handed to a
call, and a two-dimensional class array read through a row pointer. 600 programs at seed
120000 agree.

A third shape passes a class of two integers and a double by value, so the double travels in
a vector register while the integers take two integer ones; 600 programs at seed 120000 agree.

A fourth calls a class-returning function through a function-pointer array element, and a fifth
walks two levels of class pointer (`(*q)->x` and `(**q).y`); 600 programs at seed 120000 and
600 at seed 777000 agree.

A sixth divides a class field as unsigned, and a seventh switches on a field of a class array
element reached through two levels of pointer; both seeds agree on those too.

An eighth scales class pointer arithmetic and takes a difference of two class pointers, and a
ninth shifts a class field both as signed and as unsigned; both seeds agree.

A tenth copies a class through pointers and between array elements, and an eleventh returns a
class from a recursive call; both seeds agree.

A twelfth passes a two-word class in the sixth argument slot, where the first word takes the last
integer register and the second goes on the stack; both seeds agree.

A thirteenth prints a double with `%f`, which makes the caller declare how many vector registers it
used; both seeds agree.

A fourteenth switches on a class-returning call's own field, a fifteenth declares a class local
inside a loop body, a sixteenth nests three conditionals between class values, and a seventeenth
passes two classes where the callee mutates its copy of the first; both seeds agree on all four.

An eighteenth reads the same eight bytes of a union as a double, as an integer and as a byte;
both seeds agree.

A nineteenth stores negative values in `I8`, `I16` and `I32` class fields and reads them back
sign-extended; both seeds agree.

A twentieth writes a global class instance and a global array of classes, and a twenty-first
reads and writes a global double array; both seeds agree.

A twenty-second divides a class field as signed with negative operands, and a twenty-third reads a
class-returning call's member inside another call's argument list; both seeds agree.

A twenty-fourth walks a pointer to an array of classes, where one step is a row, and a
twenty-fifth indexes a class array with a value a call returned; both seeds agree.

A twenty-sixth puts a union inside a class and an array of unions inside another class, and a
twenty-seventh takes bitwise operators on class fields and then a short-circuit condition built
from them; both seeds agree.

A twenty-eighth takes compound assignment and increment on class fields, and runs a `for` whose
loop variable is a class field; both seeds agree.

One line of that probe is not a bug. `I32 q=-5; U32 r=3; q/r;` answers 1431655763 in C,
because C's usual conversions make both operands unsigned, and 4294967295 here, because HolyC
promotes both to `I64` first and keeps the sign; `q%r` is the same story. That is why the
generator in `scripts/diffgen.py` spells every operand type out, and why a mixed signed and
unsigned division is a difference between the languages rather than a compiler bug.

`examples/abi.sh` checks the calling convention against gcc itself: five programs written
twice, once in HolyC and once in C, both linked against the same gcc-compiled `examples/abi/lib.c`,
their output compared line for line. `calls` covers scalar arguments and returns, a class of two
integer words, three classes whose eightbytes mix floats and integers, a class of one `F64`, nine
doubles in one call and the seven-integer-plus-two-double mix; `wide` covers a twenty-four byte
class through memory, a class holding a pointer, a fifteen-byte class, a class whose second field
is a `U8`, a class argument that arrives after the integer registers are gone, and a varargs print
of nine doubles; `small` covers the two class sizes no register width matches - exactly eight
bytes, which travels in one integer slot, and three bytes, which travels packed - and passes the
eight-byte class through a `...` list, where the value is one word and nothing else; and `big`
covers the class of more than sixteen bytes through memory - a value in, a value back, a value
between two integer arguments, a value beside a double, and a value returned from one call
straight into the next. All five agree with gcc. A check that compares against a compiler rather than a
remembered number is the only kind that catches a wrong register.

A randomised differential run against gcc found the next one, and it was the kind this project
exists to catch: a cast to a narrow integer did nothing outside a store. `(U8)540` stayed 540 in
an argument, in a sum and in a comparison, and only came out 28 when it was assigned to a `U8`
variable, because the store truncated it. A generated program answered 359 where gcc answered
341: a value that should have wrapped to 28 stayed 540, and a `>` went the other way.
`scripts/diffgen.py` writes a small random program twice - once in HolyC, once in C - builds
both, runs both and compares the exit codes; it keeps any mismatch as a probe. On the first run
7 of 40 programs disagreed; with the cast fixed, 200 of 200 agree. `examples/castnarrow.HC`
pins the shapes: `(U8)540` is 28 in an argument, in a sum and in a comparison, `(U16)0x12345`
is 0x2345, `(I8)-200` is 56 and `(U32)0x1234567890` is 0x34567890.

The same run found the second one, in the type of an arithmetic expression: `l.or(r)` took the
left operand's type, so `U32 u; I64 b; u-b` was typed `U32`, the backend cut the result back to
32 bits, and `u-b` answered 4294967196 where C answers -100. `expr_type` now applies the usual
arithmetic conversions - a narrower operand converts to the wider one, a type narrower than an
`int` is promoted to a signed `int` first, and at the same width an unsigned operand makes the
result unsigned. `examples/mixedwidth.HC` pins the shapes: `u-b` is -100, `b-big` is
-3999999800, `U8 100 - U16 200` is -100, and `big+b` is 4000000200.

One difference the differential run found is *not* a compiler bug, and the generator now spells
the type out for it: a bare literal is an `int` in C and an `I64` in HolyC, so `U32 - 938` wraps
to 4294966376 in one language and gives -920 in the other. `scripts/diffgen.py` writes literals
as `(I64)938`, compares like with like, and 300 of 300 programs agree.

The generator now reaches further than the shapes that found those two bugs: a `switch` with a
falling-through case, a loop inside a loop with `continue` and `break`, a pointer to a pointer
read twice, a class field written through a pointer, `sizeof` of a type and of a class, unsigned
division and modulo, a comparison chain (`(a<b)<c`), and signed `I8`/`I16`/`I32` arithmetic next
to the unsigned ones. Forty programs carry all sixteen shapes - the rarest, a class field written
through a pointer, appears in nine - and 300 of 300 agree with gcc.

The generated programs were one function plus `main` with globals, which left the calling
convention untested by random code, so the generator now writes four functions before `main`:
`I64 fi(I64,F64)` with locals of its own, `F64 ff(F64,I64)` with a branch, `I64 rec(I64)` that
calls itself behind a depth guard, and `I64 fc0(C0)` taking a class by value. A statement may
call any of them, including an argument that is itself a call (`fi(fi(3,1.5),2.5)`) and a class
built at the call (`fc0(mkC0(4,5))`). Over thirty programs the calls appear as recursion 16,
`fi` 6, nested `fi` 6, `ff` 6, `fc0` 11 and `fc0(mkC0(..))` 11, and 300 of 300 programs agree
with gcc.

The programs grew to twenty to thirty statements, with a function pointer called through a
variable, an array of classes, and a loop inside a condition inside a loop. Five hundred of them
produced three mismatches, and one was worth the name: `(I8)a1 / ((a1 & 31) + 1)` with `a1` a
`U32` divides as an unsigned value in C and as a signed one in HolyC, because C's `int` is 32
bits and an `unsigned int` operand makes the division unsigned, while HolyC's 64-bit `int`
converts the `U32` to a signed `I64` first. That is the same language difference as the literal
above, not a compiler bug - and it is why the generator now casts both operands of a division,
a modulo and a shift to a named 64-bit type: with that, 500 of 500 and 100 of 100 agree. The
other two mismatches were not reduced one by one; both contain the same unsigned-versus-signed
division or shift shape, and a mismatch that survives explicit operand types would be a real
compiler bug worth chasing.

A thousand programs of that shape then agreed: 1000 of 1000, not one mismatch. With the operand
types spelled out the generator no longer writes a shape the two languages read differently, so
from here a mismatch it reports is a compiler bug by construction - which is what makes the next
run worth believing.

The generator now also writes an argument whose type is not the parameter's, which is the shape
that made a call convert nothing: `ff(11, a3)` hands an integer to an `F64` parameter and
`fi(f0, 7)` hands a double to an `I64` one, and C converts both at the call. Three hundred
programs agreed with gcc, then a thousand more on a fresh seed range - 1000 of 1000 - which is the
layer the conversion work added being hammered by random code rather than by the four hand-written
shapes in `examples/abi/calls`.

The comparison used to be the exit code alone, which is one number out of a whole program: two
builds can agree on the last answer while disagreeing about everything on the way there. A
generated program now prints its intermediate values - every integer with `%d` and every double
with `%f`, through the print statement on the HolyC side and `printf` on the C side - and the two
runs are compared line for line as well as by exit code. Three hundred programs agreed, then a
thousand more on a fresh seed range. The check itself was verified the way the ABI check was:
adding one printed line to the C twin only, with the exit codes still equal (89 against 89, 70
against 70, 56, 57), turned five of five programs into reported mismatches naming the first
differing line.

The generated shapes then grew to match the hand-written probes: a `switch` with a `default` and a
case that falls into it, a `break` that leaves only the inner loop, an array of classes written
through a pointer, a function pointer held in a class field and called through it, and an `F64`
expression with several operators, kept inside a bounded range so a later cast to an integer stays
defined. Over thirty programs the counts are switch-with-default 11, nested break 18, class array
through a pointer 9, function pointer in a field 11 and float mix 13, and 300 of 300 programs
agree with gcc on the printed output and the exit code both.

The first `F64`-heavy run reported four mismatches in thirteen hundred programs, and chasing them
found a flaw in the generator rather than in the compiler: the `fall` shape declared a local
`I64 f%d`, which shadows the global `F64 f%d` of the same name, so every later shape that treated
that name as a float was reading an integer. Renamed to `fs%d`, the same seed ranges - 300 and 1000
programs - came back clean. The shapes are an `F64` function pointer taking and returning doubles, a
class of two doubles passed by value into a generated function, a `F64` array summed in a loop with
an `I64` index, and a `(I64)(F64)(I64)` cast chain; over thirty programs they appear 17, 15, 18 and
7 times.

The types grew next, because every generated function was `I64` or `F64`: a `U8` return and
`U8`/`I16` parameters called with arguments deliberately wider than the parameters, a class with a
byte field next to a 64-bit one, a pointer to a class field written through the pointer, and a
string read through a `U8 *` with an index in a loop. Over thirty programs those appear 15, 11 and
23 times beside the narrow call in every one, and 300 of 300 programs agree with gcc on the printed
output and the exit code. A `U8` parameter handed a wider value truncates it the way C does, which
is what the wider arguments are there to check.

`F32` is the last divergence the ladder knows about, and the corpus says fixing it costs nothing
there: across the whole mirror the name appears once, in the type-name string table in
`Compiler/CInit.HC`, and never as a declared type, and `float` does not appear at all. A real
four-byte `F32` would change the size of no compiled corpus file. It is still eight bytes here,
for the reason written down above.

A function declared with `...` now gets HolyC's own `argc` and `argv` in its body. They are not
parameters the source writes: the caller passes its extra arguments as a count and an array, and the
language binds the two names inside the body. The caller builds the array - eight bytes per argument
in a frame temporary - and hands the count and the address over as two more arguments, so the
ordinary register and stack machinery places them; the callee binds them after its declared
parameters, which is where the caller put them. `I64 Sum(I64 a, ...) { for (I64 i=0;i<argc;i++) t=t+argv[i]; }`
answers 16 for `Sum(10,1,2,3)` with `argc` 3, and 5 for `Sum(5)` with `argc` 0. A call through a
pointer to a `...` function builds the array the same way, from the parameter list the declarator
wrote - `ast::FnSig` carries it and `program.fn_sig(&ty)` finds it - so
`I64 (*fp)(I64, ...)=Sum; fp(10,1,2,3)` answers 16 too, and a call nested in another call's
arguments (`Sum(1, Sum(2,3), 4)`) answers 10 because each call site gets its own array slot. That took `holycpp
files` from 368 to 386 compiled and the project's backend refusals from 2,911 to 2,676 - more than
the 370 a zero binding predicted, because a zero `argv` cannot be indexed.

HolyC's runtime-format print is now a print: `"" msg,dft;` puts the empty literal in front to make
the statement a print and hands the value after it over as the format, which is how the corpus writes
`U8 *msg="..."; "" msg,x;`. The parser gives `Concat([Str(""), Ident("msg")])`; the format is taken
from the value when the literals around it are empty, and a non-empty literal joined with a value is
still refused, because that is a real concatenation and the backend would have to build a string.
That took `holycpp files` from 380 to 382 compiled and the project's backend refusals from 2,671 to
2,659, measured on that commit; the include resolution that landed after it moved the ladder
again, and the counts further down are the ones to trust.

A `$...$` DolDoc command is a string, and in a global initialiser it is the address of that
text. `U8 *imgs[GT_ENTRIES_NUM]={NULL,$IB,"<NOT>",BI=1$,...}` is how the mirror writes its icon
tables, and the pointer path only knew a string literal, an address and a function name, so the
whole table was refused as "a value that is not a constant" - twelve files had no assembly over
it. Measured: `holycpp files` goes from 350 to 371 compiled and the project's backend refusals
from 3,099 to 3,081, measured on that commit; resolving a class name by the file that uses
it later took the refusals to 1,118. Checked that the stored value is the text: `names[1]` prints
`$IB,"<NOT>",BI=1$` and `names[1][0]` is 36, the `$`.

A function's address in a global initialiser is data. `I64 vect[4]={&IntMy40,&IntMy41,&IntMy42,
&IntMy43};` is how the mirror builds an interrupt vector table, and the pointer slot knew a
string literal, `&global` and a bare function name but not `&Fn`, so the whole list fell to "a
value that is not a constant" and then to `__toplevel`, where an initialiser list cannot be
written: the file lost its assembly over it. Measured on that commit: the project's backend
refusals go from 1,118 to 1,117, and `holycpp files` stays at 381, because the file that needs
it also writes `interrupt U0 IntMy40()` and that flag belongs to the front end. Checked with
gcc: `v[0]==&A && v[1]==&B` holds and the two addresses differ, so `probes/fnaddr.HC` joined
the sweep, which is 574 pass, 0 refused, and 13 skipped for having no C twin.

A class is copied by its own size, not by a whole word. `class T{U8 a,b,c;};` is three bytes,
and `arr[1]=arr[2]` stored eight: the five bytes after the element were clobbered, so the next
element's first fields read back as zeros, and the same through a pointer (`*p=arr[1]`). Nine to
sixteen bytes were stored as two words, up to sixteen bytes for a class that may be twelve. There
was no error and no warning - only the wrong numbers - which is why the copy is now byte for byte
at the class's own size, the way a class of more than sixteen bytes was already written. Found by
differential probing, not by reading the emitter: `arr[1]=arr[2]` alone looked right, and the
damage only showed once the array was printed. Measured on that commit: `holycpp files` goes from
381 to 385 compiled and the project's backend refusals from 1,117 to 1,101. `probes/smallclass.HC`
holds the case with its C twin, and the probe sweep is 575 pass, 0 refused, 13 skipped.

A class result handed straight to another call is two words, not one. `take(mk(7))` passes the
class `mk` returned to `take`, and the argument counter only asked the shape of the expression:
a name, a field or an element got its type's word count, and a call was always one word. The
value comes back in rax:rdx, so the second word never travelled and the callee read it out of
whatever rsi happened to hold - gcc printed 80 and this compiler printed 194, with no error
anywhere. The type now comes from the call too, and both words go on the stack in the order the
pops want. Measured on that commit: `holycpp files` goes from 385 to 386 compiled and the
project's backend refusals from 1,101 to 1,097. `probes/classcallarg.HC` holds the case with its
C twin, and the probe sweep is 576 pass, 0 refused, 13 skipped.

The same two words are owed through a function pointer. A call through a pointer has its own
argument counter and its own pushes, so `fp(mk(7))` kept the old shape: the first word travelled
and the callee read the second out of rsi - 222 where gcc says 71 - while `fp(m)` with a named
argument was already right. Both paths now count the words from the argument's type and push
rax:rdx for a value that has no address of its own. Measured on that commit: the ladder does not
move - 386 compiled and 1,097 refusals - because this was a wrong answer, not a refusal.
`probes/fptrclassarg.HC` holds the case with its C twin, and the probe sweep is 577 pass.

Past the sixth register a class goes on the stack, and a call's result has no address to push
from: `many(1,2,3,4,5,6, mk(40))` stopped with "this expression is not assignable yet" while the
same class in a named variable went on the stack correctly. The value is in rax:rdx, so both
words go on the stack, the second one first so the first lands at the lower address. The ladder
does not move - 386 compiled, 1,097 refusals - because this was a refusal, not a wrong answer;
what changes is that the program now builds and prints what gcc prints, 422.
`probes/classstackarg.HC` holds the case with its C twin, and the probe sweep is 578 pass.

A print with no format takes the value's own: `"" x;` prints an `I64` as its decimal, a float as
`%f`, and a `U8*` as the text it points at. That was refused as a concatenation the backend cannot
build, which it is not - the empty literal in front is what makes the statement a print, and the
value after it is what to print. A type this cannot name is still refused, because the wrong
format prints a number that looks plausible and is not the value.

A call through a function pointer converts its arguments the way the pointer's declarator says.
`F64 (*dp)(F64,F64)=dadd; dp(7,1.25)` handed the 7 over in an integer register and printed
1.250000 where C prints 8.250000: both the register file and the value follow the declaration, as
they already did for a direct call. The parameter list comes from the same `FnSigs` entry the
`...` pointer path reads, so an `F32` parameter still receives a four-byte float, `dq(2.5,3)`
still hands the 3 over as an integer, and a pointer with eight integer parameters still spills
onto the stack. Checked against gcc on seven shapes - integers, `F32`, `F64`, float to integer,
eight integers, three doubles, and integers handed to double parameters - every printed line
agrees.

A `sizeof` in a global initialiser was refused as "a value that is not a constant", even for a
primitive: `I64 g = sizeof(I64);` stopped the whole file while the same expression worked inside a
function, because the constant folder knows values and has no layouts or typedefs to measure a type
with. The `sizeof` is now folded to its number before the fold runs, so `sizeof(U8)+3` and a
`sizeof` nested in a bigger constant expression fold too, and the number is the same one the
function-level `sizeof` gives. That took `holycpp files` from 359 to 368 compiled and the project's
backend refusals from 2,932 to 2,911.

A `U64` converted to a double came out negative above 2^63. `(F64)(U64)0xFFFFFFFFFFFFFFDE` answered
-34.000000 where C answers 18446744073709551616.000000, because `cvtsi2sd` reads a signed value; the
differential generator found it in a program that folded a `U64` into an `F64` and printed it. The
unsigned form - halve, convert, double back - is emitted for a `U64` source in a cast, in an
argument conversion and beside a double in an arithmetic expression, and `(F64)0x8000000000000000`
now answers 9223372036854775808.000000 the way gcc does. An argument conversion needs the same rule
as a cast, or the callee receives a signed reading of an unsigned value: `F64 tof(F64 x); U64
a=0xFFFFFFFFFFFFFFDE; tof(a)` answers 36893488147419103232.000000, which is what gcc answers for the
same program.

A call whose result is assigned left the stack eight bytes off 16-byte alignment at the call,
which nothing noticed until a stdlib lane linked a real `malloc`: the assignment pushes the
destination address, the call's padding was computed from the argument count alone, and the padding
was pushed after that address and never released, so the assignment popped the padding and stored
through a garbage pointer. `U8 *p; p = malloc(16); p[0]=7;` compiled, linked and segfaulted inside
`malloc`'s aligned move. The padding now counts the pushes already on the stack (a `stack_extra`
counter, incremented by the assignment's address push and by a variadic call's arguments) and is
released with the arguments, so `examples/abi/calls` can call `malloc` through `alloclong` and print
7 the way gcc does. `abs(-7)` never showed it because a callee that touches no aligned memory does
not care.

A direct call to `printf` used to be refused: `printf("v=%f\n",d);` stopped with "unknown name
printf in the backend", because the print statement was the only place this backend set `al` and
placed the variadic arguments. The print statement and a `printf` call are the same thing spelled
two ways, so the placement now lives in one place and both use it: the format in `rdi`, each
argument by its type - a float in the next vector register, everything else in the next integer
one, past the registers on the stack - and `al` counting the vector registers. `examples/abi/calls`
calls `printf("direct %d %f %d\n", 5, 2.5, 6)` directly and prints the same line gcc does, and the
print statement next to it still prints the same line gcc prints.

A call through a function pointer now places its arguments the same way a direct call does,
and its result has the type its pointer names. `F64 (*p)(F64)=Twice; p(1.5)` had no type at
all - the return type was read off the pointer only when the target was a class - so the value
went into an integer register while a `%f` print read `xmm0`, and `"ind=%f\n", p(1.5)` printed
6.500000 where gcc prints 3.000000. The `calls` program now carries a union passed by value, an
indirect call with a float argument and a float return, and a class holding a function pointer
that is called through the field; `wide` a class of two pointers, a class nested in a class whose
second word is an `F64`, a class holding an `F64[2]` and one holding an `I64[2]`, and the two
register-boundary cases - a class first followed by five integers, which fills the sixth integer
register exactly, and the same call with a sixth integer, which pushes the class to memory. All
of them agree with gcc.

`examples/run.sh` builds, links, runs and checks all one hundred and eighteen examples. Four of them
are the C ABI itself, because getting it wrong is silent: a class passed by value (nine to
sixteen bytes go in two registers - handing over the first word and reading the second
half out of the saved frame pointer made `Sum(q)` return 180 for 42), a float argument, a
class in the middle of the argument list, and a varargs call through HolyC's print
statement. Four more came from the float and initialiser probe: an `F32` carried as a double (a
four-byte slot with eight-byte arithmetic made `F32 a; a=1.5; if (a==1.5)` false), `-3.7`
negated as an integer instead of by its sign bit, `I64 a[3]=1,2,3;` storing only the last
value in the first element, and `s++` on a `U8 *` moving eight bytes and truncating the
pointer to a byte - which walked off the end of every string. `F32` is now eight bytes,
which is not the C ABI's `F32`; use `F64` for anything that has to match C. That divergence is
measured: a C function `float halff(float x)` returns 1.500000 for `halff(3.0)` when the caller
is gcc and 0.000000 when the caller is this backend, because four bytes of a double's bits in
`xmm0` are not a `float`. Inside one program it is consistent, which is why the eight-byte
`F32` was the right trade; across the C boundary it is not, and it is written down here rather
than papered over.

An `F32` now crosses a call as a real four-byte float, and the measurement above now agrees: a C
`float halff(float)` returns 1.500000 to a gcc caller, and a HolyC `F32` function called from C
returns what C returns. The narrowing follows the callee's declaration rather than the argument's
type, because `halff(3.0)` hands an `F64` expression to an `F32` parameter and still has to pass a
float, and a `float` return comes back in `xmm0` as a float and is widened on arrival.
`examples/abi/lib.c` now carries `halff`, `addf`, `takef` and `f9f` - nine floats, so the ninth
goes on the stack - and `wide.HC` defines an `F32` function its C twin calls. A third pair, `indirect`, makes every
call through a function pointer - two `F64` parameters given integers, three doubles, an `F32`
parameter, a float to integer and eight integers - so the parameter list the declarator writes is
what the check pins down. All three agree with gcc: seventeen, sixteen and five lines.

What is still eight bytes is an `F32` in memory: a local, a global, an array element, a class
field. The conversion happens where a value crosses a call, so an `F32` handed to C and handed
back is right, while a pointer to a HolyC `F32` array is not a `float *` to C. Use `F64` for
anything whose layout C reads. The size is the first thing that shows: `sizeof` of a class holding
one `F32` is 8 here and 4 in C, and of a class holding two is 16 against 8. A class `{F32 f; I64 a;}`
is 16 bytes in both, so the layout matches until the value is read: a C function returning
`(float)s.f + s.a` answers 3.500000 for `f=1.5, a=2` when its caller is gcc and 2.000000 when its
caller is this backend, and a C function returning `p->f * 2.0f` answers 3.000000 against
0.000000, because the four bytes C reads there are the low half of a double. Making that four
bytes means a conversion at every load and store of an `F32` lvalue, not only at calls; the corpus
costs nothing (the name appears once in the whole mirror, in a type-name table), but the change is
a load/store refactor and is not done.

Fixing that uncovered a bug that had been invisible: the return-value move was emitted before the
`.Lret` label, so every explicit `return` jumped over it and only a function that fell off its own
end handed its value over the C way. It stayed hidden while the move was a plain copy of bits
already in the right register, which is the case for an `F64` return and why `Twice` worked; it
became visible the moment an `F32` return had to convert, and gcc read the low four bytes of a
double and printed 0.000000 for `Halve(5.0)`. The label now comes first, and the class returns
that were being skipped with it are fixed too.

An argument is now converted to the parameter's type at the call, which is what C does there and
what this backend was not doing. `F32 takef(F32 x); takef(3)` printed 0.000000 where C prints
9.000000, because the argument was placed by its own type - an integer in an integer register -
and the callee read a vector register nobody had written; a float handed to an integer parameter
had the mirror of it. The conversion follows the callee's declaration, so both the register file
and the value come from the parameter: an integer becomes a double with `cvtsi2sd`, narrowed to a
float when the parameter is `F32`, and a float becomes an integer with `cvttsd2si`, on the
register path and on the stack path alike. `examples/abi/calls` prints
`conv=9.000000 2 8.000000 3.000000` from `takef(3)`, `takeint(1.9)`, `dmix(2,3)` and `addf(1,2)`,
the same as gcc. A name declared twice with different parameter types gets no conversion at all,
because guessing which declaration the callee was compiled from would be worse than passing the
bits as they are. A call through a function pointer has no parameter types to read, so it still
follows the argument's own type - the one place this conversion cannot happen, and a reason to
prefer a direct call when the two types differ.

That is not a small hole. `F64 dadd(F64,F64); F64 (*dp)(F64,F64)=dadd; dp(7,1.25)` answers 1.250000
here and 8.250000 in C, because the `7` goes to an integer register while the callee reads the
vector one - the direct call of the same function answers 8.250000. Closing it means carrying the
parameter list of a function-pointer declarator from the parser into the backend, which drops it
today; it is written down rather than guessed at.

`__DATE__` and `__TIME__` are refused, and that is a decision rather than a gap in the
backend. They are not builtins in TempleOS: `Kernel/KernelA.HH` defines them as
`#define __DATE__ #exe{StreamPrint("\"%D\"",Now);}` and the same for the time, a DolDoc
exec that runs at compile time. Three files in the mirror use them. Reproducing that means
running DolDoc during compilation, which this backend does not do, so it refuses instead of
inventing a date.

A class larger than sixteen bytes now goes through memory, which is what the C ABI does
with it: an argument is copied onto the caller's stack and takes no register, and a return
is handed a pointer to write through, in `rdi`, so every other argument shifts one register
along. `examples/bigclass.HC` passes and returns a twenty-four byte class in the middle of
an argument list and at the end of it, and the same program built with gcc gives the same
answer. What used to be here, a probe of `Outer` with an `Inner` field that returned 1 where
6 was right, is fixed.

The same class goes through the rest of its shapes in the suite: passed in and returned by
one function (`bigswap.HC`, 56), nested inside another class (`bignest.HC`, 200), as the
seventh argument past the six registers (`bigseven.HC`, 36), and through a function pointer
(`ifnbig.HC`, 6 - that one answered 9 for 6 before, because an indirect call still handed
over a single word for it).

Two more shapes of it are in the suite: a field of a class a call returned
(`bigfield.HC`, 116 - `Make(2).a` has no variable to address, so the base is evaluated
into the temporary the callee filled), and a whole class copied through a pointer
(`derefbig.HC`, 200 - `*p=c` and `Big d=*p`).

One part of that shape is still refused rather than answered: a function that promises a
class of more than sixteen bytes and returns something that is not that class. TempleOS's
own `Adam/Opt/Utils/Merge.HC` declares `CDirEntry MGFind(...)` and returns a pointer, and
copying that pointer's bytes out as if they were the class would be a silent wrong answer,
so the backend says "this function returns a class of 1536 bytes, but the value is a
CDirEntry" and stops. Six files are refused for that, and it stays a refusal by choice:
TempleOS compiles the mismatch because it does not check types at the return, and this
compiler is meant to be tidy rather than bug-for-bug compatible. The difference is
deliberate, and it is one of the reasons the compiled count below is 386 rather than the
392 a build that copied the pointer's bits would report.

`examples/grid.HC` is the second dimension. A type kept one array slot, so the second pair
of brackets vanished: `I64 grid[3][4]` stepped eight bytes a row instead of thirty-two, and
`Panel *panels[Y][X]` indexed twice read as the class instead of a pointer to it. A type now
carries a dimension list, and a global's size multiplies every dimension once - a doubled
count made `I16 elevations[1024][1024]` a two-terabyte global, which is how the mistake was
caught: the assembler ran out of room for it.

`examples/rowstep.HC` is the pointer arithmetic on top of that layout. `a+1` on
`I64 a[3][4]` moved a whole row, but the type of `a+1` was a plain `I64 *`, so `*(a+1)`
loaded the row's first integer instead of being the row's address, and the `+2` after it
added sixteen bytes to a number that was never an address: the program segfaulted. A
pointer whose pointee is a row now keeps the row's dimensions, its step is the row's size,
and dereferencing it is the row. `*(*(a+1)+2)` answers 6, which is what gcc answers.

`examples/classidx.HC` is the other half of the same work. An index into an array of
classes steps one class, and the backend was stepping one word: `Big g[3]; g[1]` landed
inside `g[0]`, so every store through it overwrote a neighbour and `Sum(g[1])` read the
wrong fields. The element size now comes from the class table. Two smaller corrections came
with it. A built-in type name is a type and never a class, because `Kernel/KernelA.HH`
really does declare `I64i union I64` and `I32i union I32`, and letting that union answer for
`I64` made every `I64` local a 512-byte slot and made `x = y` look like a class copy. And an
array dimension the parser cannot fold is still an array: `CMemUnused
*heap_hash[MEM_HEAP_HASH_SIZE/sizeof(U8 *)]` is an array of pointers, and dropping the
brackets made `heap_hash[i]` read as the class those pointers point at.

Six more are the closest thing here to running TempleOS code: a linked-list queue with
insert and count, a bubble sort over an array reached through a pointer, a byte-copy loop,
a class passed in and returned by value, a `goto` back to a label inside a loop, and
`continue` in a nested loop.

Nine more are the rest of that probing batch: a pointer difference in elements, a class
among stack arguments, a call through a function pointer with a class argument, a class
field that is itself a class, an array of classes inside a class, byte stores through a
pointer, a `switch` on a `U8`, a `for` with a comma step, and `do/while`. Four of them were
wrong when first written - the stack argument lost a field, the indirect call passed one
word, and `q-p` returned bytes - which is the point of writing them down.

Three of the forty are bugs the probing found in the same evening: a function
returning a class (the words come back in rax:rdx, and returning the address instead left
`q=Make(20,22)` with 20 in one field and nothing in the other), a local array of a
class (`Item a[4]` was given eight bytes of stack, because a class name was taken as a
size on its own, and it wrote over the saved frame pointer), and `p+2` on a class
pointer, which moved two bytes instead of two elements. Six more
are the shapes the corpus itself exposed rather than invented exercises: a bare `case:`
that takes one more than the case before it, one label name written twice in a function,
a global named after a register, two declarators on one line, inheritance with a union in
the middle, and `sizeof` in an array dimension. Each one exits with the answer worked out
from the language rule, not from what the compiler happened to print.

Pointed at the whole TempleOS mirror (`--include mirror/TempleOSCD`), the same 99 files
yield 152,425 tokens instead of 136,584 and 702 functions instead of 649, and the compiled
count falls from 12 to 10 because the headers bring in code the backend does not handle
yet. That is the honest direction: including more of the program exposes more of the gap.

The backend's own score is measured, not claimed: `holycpp corpus corpus/files` reports
how many files it accepts whole, and today that is 12 of 99, with the 87 refusals counted
along with the constructs they asked for (11,594 of them). That count went up when
`switch` started compiling, and that is correct: a switch used to be one refusal and its
body was never looked at, so its inner gaps were hidden. That number is the honest size of the
remaining backend work.

The kernel's `_intern` declarations parse now - a flag word, an interrupt number, then a type,
as in `_intern 0x7E I64 Bsf(I64 x);`, 63 of them in `KernelB.HH` - and the project's backend
refusals fell from 1,097 to 975 because of it. What that number means for a call is not
settled, and this compiler does not pretend otherwise: a call to such a routine is still
emitted as a plain `call`. TempleOS's own compiler keeps these codes as opcodes of its own
rather than interrupt calls (`OptPass012.HC:912` folds `IC_BSF` into a `Bsf` on an immediate;
`OptPass3.HC:440` and `OptPass4.HC:620` list the same codes), so the argument and return
registers of an `int 0xNN` call are unmeasured, and the only `0x7E` in the kernel outside the
compiler is a character bitmap (`StrA.HC:354`). Emitting `int 0xNN` on that guess would be a
wrong lowering that looks like progress. If the corpus later shows a plain call failing where
TempleOS used an interrupt, the convention gets measured from the kernel's own tables first.

A file's top-level statements are run, not dropped. HolyC runs them when the file is loaded,
and this backend used to walk straight past them: `I64 g=1; g=5; I64 main(){return g;}`
compiled and returned 1, and `Demo/Graphics/Blot.HC`, which is nothing but top-level drawing
calls, compiled to code that did nothing. They are emitted as a function of their own, in the
order the source wrote them, and the entry point - `Main` or `main`, whichever the file has -
calls it before the body, which is the closest a standalone program gets to "when the file is
loaded". One thing that is not the same: TempleOS runs those statements once, when the file is
loaded, and here they run again if the entry function is called again - nothing in the mirror
calls `Main` twice, so a call counter is a step not yet taken rather than a bug found. The count moved because the compiler stopped lying: `holycpp files` falls from 380 to
349 compiled and the project's backend refusals rise from 2,891 to 3,119, since 31 files that
used to compile while silently skipping their top-level code now stop at a construct the backend
cannot write - `asm` blocks, `TEXT_COLS`, a member access it cannot type. A file that compiles
now does what it says, and the smaller number is the honest one.

`#include` is expanded before the lexer: a quoted path is resolved against the file's own
directory and then the search path (`--include DIR`, where `::/` is the mirror root), and
a header that cannot be found is reported with its line instead of disappearing, and a
name written without an extension is tried as `.HC` and `.HH`, which is how TempleOS
writes `#include "SpriteEd"`. That
matters because a TempleOS file is a fragment: without its headers, a compiler sees names
it has no way to resolve, and the honest answer is to say so.

A leading `/` was tried as the image's root rather than this machine's, so that
`/Kernel/KernelA.HH` would also be looked for under the directory of the file that
includes it. It finds 21 more headers - the reports of a missing one drop from 66 to 45 -
and the rest of the kernel comes with them: the compiled count falls from 345 to 344, the
semantic errors rise from 1,973 to 1,976 and the project's backend refusals from 2,950 to
3,137. A leading slash is now joined to the tree root rather than this machine's, and `::/` and
`~/` are resolved against the mirror the same way, so that on the full mirror no include is
reported missing at all: every one of the 507 files finds its headers.

`holycpp project <dir>` treats a whole tree as one program, which is close to how
TempleOS is built: its source is one namespace, and most files carry no `#include` at all
because they expect everything else to be present. It is an approximation, and the place
it showed was duplicate class names: fourteen class names are defined in more than one
file (`Unit` is a checkers piece in one app and a soldier in another), and a flat namespace
can only hold one of each. That is not how TempleOS reads them, because it never compiles
two programs as one unit: each file means its own definition. So every definition is kept,
and a name - a class or a global - resolves to the definition the using file wrote, then
one from the same directory, then the last in the program: the same rule in the semantic
pass and in the backend, so the two cannot disagree about an offset. Measured on the full
mirror: the project's semantic errors fall from 1,976 to 41 and its backend refusals from
3,081 to 1,097, and the field collisions drop from 903 to 21, all of them semantic - the
backend now reports none. What is left of them is the collision one level down, a name that
is an `I32` in one file and a class instance in another, and a function defined twice with
different parameters. `holycpp files` remains the number to trust for "how much of this
corpus compiles", because it compiles each file with its own definitions. A constant defined anywhere in
the tree is visible everywhere, the way `#define RT_I64 10` in a kernel header reaches a
compiler file that never includes it. A name is shared only when every file that defines
it agrees, no file declares it as anything of its own, and its body is a literal or a
parenthesised expression of literals and other shared constants; a shared name is also
never pasted next to a string literal, where it would stop being text, and never after a
dot, where it names a field rather than a macro. A file also sees the classes written next to it before the rest of the tree, because
several programs define the same class name differently: `Unit` is a checkers piece in one
app and a soldier in another, and `MySpring` is defined in six files. On the full mirror
that is 507 files, 1,599,427 tokens, 13,118 top-level items, 8,320 functions, 880 classes,
1,512 globals, 49,995 checked calls and 87,687 checked member accesses, in about seven
seconds of wall time on this two-core machine - and `holycpp files`, which compiles each file
on its own, in about twelve. All 507 files parse in project mode, 0 semantic errors are
reported, and the backend refuses
945 constructs. The largest single group in both is no longer the duplicate class names -
resolving a class name by the file that uses it took the field collisions from 903 to 135 -
so what is left is the host names and the `asm` blocks the backend does not write. Every
one of those numbers is printed by the tool rather than claimed
here, and they are re-read from the tool each time this paragraph is touched.

`holycpp files <dir>` answers a different question, one file at a time: how far each file
gets when it is compiled alone. It is not alone in the dark, though: the classes, globals,
signatures and constants of the rest of the tree are loaded first, which is what a HolyC
file expects. On the full mirror that is 507 files read, 498 parsed, 498 type-checked and
392 compiled to assembly. The gap between 496 and 392 is where the
backend work is, and it is the number to watch: the parser and the checker are done on
this corpus, the code generator is not.

The backend now picks a global's type by the checker's rule, which is the only way the two can
agree. `global_type` looked at the file's own declaration, then a neighbour's, and stopped: it had
no step for the kernel's globals, which every program sees because a program compiles inside the
running system. So `Demo/Games/CharDemo.HC`'s `text.font` resolved against `Demo/Games/Maze.HC`'s
`U32 text[TEXT_ROWS][TEXT_COLS]` and the backend refused `U32 has no field font` in a tree whose
checker had already stopped saying it. One rule in two places drifted apart; `is_shared_global`
- any path component named `Kernel` - is in the backend now, and the order is the file's own
declaration, then the kernel's, then the nearest neighbour. The refusal count fell from 949 to
946 and the eight `field miss: class=U32 field=font` lines in `HOLYC_DEBUG_MEMBERS` are gone.

A field of an assignment is the same value one step further. `(q = mk(7,8)).x` was refused with
"this class value needs a variable, a field, an element or a call that returns one", because the
spill that gives a class in registers an address covered a call and a conditional but not an
assignment; an assignment leaves the assigned class in rax:rdx for a chain to read, so it needs
the same spill. `probes/l37.HC` puts it beside a call inside another call's arguments, a call
inside an array index inside a printf argument, a `while` condition with a side effect, and a
recursion through a function pointer; all of it now agrees with gcc line for line, and the sweep
is 630 pass, 0 refused, 12 skipped.

A thirtieth generator shape passes a class assignment straight into a call, where the assigned
class is the argument; both seeds agree.

A thirty-first puts a call inside an array index inside a print argument - the shape that faulted -
so the generator would catch it coming back; both seeds agree.

A thirty-second switches on a field of an element a call returned a pointer to; both seeds agree.

A thirty-third indexes an array with a field of a class-returning call, twice nested; both seeds
agree. Six further seeds were run at 800 programs each - 3000000, 4000000, 5000000, 6000000 and
7000000 - and every program agreed, as did a debug build with overflow checks over the whole mirror
and over every probe: no panic anywhere.

After the three backend fixes above, every assembler file the compiler emits was checked again with
GNU `as`: 391 written, 391 assembled, 0 rejected. And the generator was run at four more seeds -
1500 programs at 900000, 1500 at 1500000, 1500 at 2000000, and 400 longer programs of sixty to
ninety statements at 500000 - with every one agreeing.

The generator now writes thirty to sixty statements per program instead of twenty to thirty, because
a longer program puts more of the shapes in one frame and that is where an interaction shows; both
seeds still agree.

A call inside an array index was the same fault a third time. `arr[printf("xy\n") % 2].x` puts the
array's base address on the stack and then evaluates the index, and the index is a call: the base
push was not counted, so `printf` was entered eight bytes off sixteen and died on an aligned move.
No output, exit 139, nothing said at compile time. The base push is counted now, and a `case 1...5:`
range counts the push of its low bound for the same reason. `probes/l42.HC` holds the shape with
its C twin, and the sweep is 635 pass, 0 refused, 12 skipped.

And a fourth time, in the call's own argument list. `seven(pr(1), 2, 3, 4, 5, 6, 7)` puts one word
of stack argument on the stack and then evaluates the register arguments, and the first of them is
a call: the stack-argument pushes, the pad word and the hidden return pointer were not counted
while the arguments were evaluated, so `pr` was entered eight bytes off sixteen. Both call paths
count them now - the direct `call <symbol>` and the indirect `call r11` through a function pointer
- and `probes/l43.HC` and `probes/l44.HC` hold the shapes with their C twins: seven printed lines
and exit 42, the same as gcc. The sweep is 642 pass, 0 refused, 12 skipped.

That sweep compares exit codes, which is what a probe is written to make visible. A sweep that also
compares printed output separates exactly five probes, and neither group is a fault: `p4`, `p5` and
`p6` print `F32` values, where this compiler keeps the documented eight-byte `F32` and so prints
`0.99999999999999989` where C's four-byte float prints `1.0000001192092896`; `l46` and `l49` print
from two arguments of one call that both have side effects, and C leaves the order of argument
evaluation unspecified, so the lines come out in the other order with the same values.

The probe files are a working set kept outside the repository: one `.HC` and its gcc-verified `.c`
twin per probe, 647 of the 659 with both. The sweep is a shell loop: build the `.HC` with
`holycpp build`, assemble the result with `gcc -no-pie ... -lm`, compile the twin with `gcc -w`, run
both and compare the exit status. Four later shapes hold with identical printed output as well:
`l52` passes a call's pointer result as a `%s` argument among six, `l53` switches on a
class-returning call's field inside two loops, `l54` uses calls as both bounds of a case range, and
`l55` holds a push across a `while` condition whose call takes a class.

`holycpp corpus <dir>` asks the same question with nothing loaded first: each file alone, no
prelude and no headers. On the full mirror it lexes 507 of 507 files (1,598,881 tokens), parses all
507 (19,884 items, 207,517 statements), type-checks 495 of them, and compiles 18 to x86-64 with 477
refused and 113,475 unsupported constructs. That is not a worse number than 349, it is a different
question - a TempleOS file expects the rest of the namespace to be there, which is what `holycpp
files` supplies - and it is the one that catches a front-end regression, because nothing outside
the file can explain a name.

Three more silent wrong answers came out of one probe batch. A float returned where the
function promises an integer was handed over as its bit pattern: `I64 F(F64 v){return v;}`
put 0x3FF8000000000000 in rax for 1.5 and the caller read 0, so `int_of(42.9)` was 0
instead of 42; the return path converts both ways now. A local array initialiser wrote
`mov qword ptr [rbp-16], 4609434218613702656`, which x86 does not have - at most a
sign-extended 32-bit immediate goes into memory - so a float array initialiser produced a
file the assembler refused; the value goes through a register. And `*p++` on a `U8 *` read
eight bytes from the string, so the classic `while(*p++) n++` counted 22 for "abc" instead
of 3: the postfix expression had no type, and the dereference fell back to a word.
`examples/floatret.HC`, gcc-verified at 42, holds all three.

The hole in the middle of a call is a different matter, and it is fixed. HolyC writes
`Touch(filename,"",,datetime)` for "use the declared default here", and the parser has kept
that hole as `Missing` all along while the backend turned it into a zero - a silent wrong
answer wherever the default is not zero. The declared default is pasted into the hole now,
but only when it can be used where the call is: every name in it has to resolve in this
compilation, and an enum constant is the only name that counts. When the file's own
prototype still names a macro it never defined, the prelude's copy of that default - the
one written where the macro was defined - is tried instead. On the mirror that fills 728
holes and leaves 122 as they were, and the compiled count and the project's refusals do not
move: 345 and 2,950 either way. `examples/holearg.HC`, gcc-verified at 42.

That feature was tried and measured twice, and the numbers say where the work is. Counting
the call sites in the mirror gives 9,272 calls whose argument count differs from the
declaration: 7,372 pass fewer arguments than the function declares, and every one of those
missing parameters has a default, so the declaration allows the short call; the other 1,900
pass more, which is what a varargs function such as `DocPrint` and `MStrPrint` looks like
when only the named parameters are counted. Filling every default in, macro or not, took the
compiled count from 345 to 251 and the project's backend refusals from 2,950 to 3,528, and
the refusals say why: `unknown name I64_MAX` 119 times, `π` 120, `JOBf_ADD_TO_QUE` 124,
`RECALCt_NORMAL` 72, `lastclass` 65. A default is written in the declaring file's macro
context - `I64 flags=I64_MAX` means what `I64_MAX` means where the prototype sits - and
pasting that expression into a call site in another file leaves the name unresolved.

Filling only the defaults that can be pasted, which is the same test the hole above uses,
is what the tree does now. A function is often declared twice - once where its default is
written and again where its body is - so every declaration of the name is a candidate and
the default comes from the first one whose expression this compilation can paste. On the
mirror that fills 8,894 trailing arguments and stops at 597 defaults that no declaration of
that function can resolve here, leaving those calls at the arity the source wrote. The
compiled count stayed 345 and the project's refusals stayed 2,950 when that was measured
(the null-pointer fix further down took them to 359 and 2,932), all 205 tests and all 118
examples pass, 359 files still assemble with 0 refused, and the probe sweep stayed at 565
pass at the time (567 after the class-string fix below). What changes is the code a short call emits: the parameters it did not name used to
pass whatever happened to be in the registers, which is a silent wrong answer the compiler
cannot see. A name the mirror declares twice with different parameter lists is left alone,
because the default then may belong to the other declaration, and the 597 calls that stay
as they are still pass whatever the registers hold - the wrong answer, not a refusal.

Two ways out of that were measured and neither is in the tree. Refusing the call out loud,
one error for every call that leaves an argument out with no default it can use, drops the
compiled count from 345 to 250 and raises the project's refusals from 2,950 to 3,016,
because a refusal abandons the call and then the file it sits in. Filling the missing
argument with a zero instead holds the ladder at 345 and 2,950 but writes 693 zeros where
the source asked for something else - the same silent wrong answer with a fixed value
instead of whatever the register held. What is in the tree is the arity the source wrote,
and this measurement next to it. `examples/defaultarg.HC` and `examples/defaultlater.HC`,
gcc-verified at 42.

The largest single refusal inside that gap is measurable and mostly not the compiler's: of
the 63 "this member access needs a type" misses the files report counts, 50 name `DocPut`
and 8 name `dc2`. `DocPut` is a function - `extern CDoc *DocPut(CTask *task=NULL);` - and
HolyC lets a call with every argument defaulted be written without parentheses, so
`DocPut->flags` is `DocPut()->flags`. This compiler has no such call, and filling the
defaults in at the call site is a piece of work it does not do yet. `dc2` is the task's
second device context, reached through the same kind of implicit call. The other five are
four locals whose type chain breaks and one `background`. So the honest statement is that
most of what is left in this count waits on one language feature, not on sixty-three
separate bugs.

A global's initialiser is data, and until this was fixed every shape the emitter did not
recognise was written as zeros: `class P{I64 x,y;}; P g[3]={1,2,3,4,5,6};` compiled to
`.zero 48`, and `I64 g[4]=1,2,3,4;` read back as four zeros. The assembler was happy and
the file "compiled", so this was a silent wrong answer in the one place nobody looks. The
emitter now folds what the source wrote - a scalar, a class, an array of words in
row-major order, a `U8` array, a string with no length, a float by its bits, a partial
list padded with zeros - and refuses what it cannot represent. Two examples hold the
shapes that work, both gcc-verified: `examples/globalinit.HC` exits 203 and
`examples/globdata.HC` exits 170.

A local is a different case, and it was refused rather than zeroed: `I64 a[4]={f(1),f(2),9,4};`
is not a table of constants, so the same emitter stopped the file with "this initialiser is
not data the backend can write", even though C runs it and the comma form `I64 a[3]=1,2,3;`
already stored element by element. A flat array of scalars or pointers whose list fits the
declared length is now evaluated element by element into the frame, each element at its own
offset; a nested list or a class element that is not constant keeps the refusal, because a
guess there would be a silently wrong value. `probes/l62.HC` holds the shape with its C twin -
an `I64` array from calls, a `U8 *` array from calls, and a class local started from a call -
printing `2 7 6 9 4 8`, `abc de` and `36`, exit 36 the same as gcc. The probe sweep is 655
pass, 0 fail, 12 skipped, and the compiled count stays at 391 because no corpus file needed
the path.

A class element is the same refusal one step on: `P q={f(10),f(20)};` fills fields at the
offsets the layout gives them, `P g[2]={mk(1),mk(4)};` copies each class value into its own
element, one brace per element works, and a flat stream fills fields in order across the
elements. A field that is itself a class, or a shape that mixes the forms, keeps the refusal
rather than storing a guess, and a list with more values than the class has fields is refused
the way gcc refuses it. `probes/l65.HC` holds all three shapes with its C twin - a
sixteen-byte class array from calls, a brace list from calls, and a twenty-four byte class
array from calls - printing the same lines and exiting 92 as gcc does.

A field that is itself a class is the same shape one level down, and it is written
recursively now: `Q q={1,mk(4)};` copies a class value into the field, `Q r={2,{f(10),f(20)}};`
stores a brace list into it, and each element of an array of classes may be its own shape, so
`P g[2]={mk(1),{f(4),f(5)}};` works. An unsized local array takes its length from the list:
`I64 a[]={f(1),f(2),f(3)};` used to have a frame slot of no length, and the stores ran past it.
What is still refused is a field of a class that is itself not constant in a form this does not
write, and a list longer than the class has fields. `probes/l66.HC` holds the nested field with
its C twin (exit 33) and `probes/l67.HC` the unsized array and the mixed list (exit 0), both
printing what gcc prints.

A field that is an array of scalars takes its own brace list - `A s={7,{f(1),f(2),f(3)}};` -
and an unsized array of classes takes its length from its list. A brace initialiser that fills
only part of an aggregate writes zeroes over the rest first, because a frame slot holds what was
there before and C zero-fills: `probes/l68.HC` prints `1 2 0 0 0 0` and `2 4 4 5 0 0` with its C
twin, exit 0. `probes/l69.HC` holds the array field and the unsized class array, exit 0.

A field that is an array takes its own values too. A string is bytes into a one-byte array -
`T a={f(5),"Name1"};`, which is how the corpus writes a name field beside a value that is not
constant - and an array of classes takes one shape per element, so `H h={9,{mk(1),{f(4),f(7)}}};`
works. A class value in that array field may leave its inner braces out - `H h={9,mk(1),mk(2)};`
is `H h={9,{mk(1),mk(2)}};` - and a flat list may fill only part of it, with the rest zeroed.
`probes/l70.HC` and `probes/l71.HC` hold the string and the class array with their C twins, each
exit 10 and printing what gcc prints, and `probes/l75.HC` the elided braces, exit 6; the
project's refusals fall from 951 to 949.

What is still refused in this class is a two-dimensional array field started from braces:
`M m={7,{{f(1),f(2)},{f(3),f(4)}}};` stops with "an initializer list is not supported by the
backend yet", and the flat form `{7,{f(1),f(2),f(3),f(4)}}` with the initialiser refusal. Both
are honest refusals rather than zeros, and neither appears in the corpus.

HolyC's power operator is a backtick, and with both operands integers it was refused
outright. TempleOS computes it in floating point: `SYS_POW` in `Kernel/KMathA.HC` takes the
base in rdx and the exponent in rax as doubles, answers in rax, and truncates with `FISTTP` -
which is why `(2`3)`2` in `Demo/ParenWarn.HC` is 64. So an integer power converts both sides,
calls libm's `pow`, and truncates toward zero, and a float power calls `pow` directly; both
calls keep rsp sixteen-byte aligned, which the float path did not do before. `probes/l86.HC`
prints `8 64 512 1 0`, `-8 4 7`, `81 1024` and the float line with its C twin, exits 8, and
the project's refusals fall from 949 to 945 while `holycpp files` compiles one more of the
507 - 392.

The largest single codegen refusal left is the assembler: `USE16` alone is refused 25 times in
the project count, and each stage below is measured on its own terms. Stage one is in: `asm { MOV RAX,5; ADD RAX,RBX; }`
emits its instructions as written, in the Intel syntax the file already uses. The subset is
MOV, ADD, SUB, XOR, AND, OR, CMP with two operands, PUSH, POP, INC, DEC, NEG, NOT, CALL with
one, and NOP and LEAVE with none; an operand may be a named register, an integer immediate or a
symbol. Everything else is refused by name - memory operands like `[rax]` and `8[rbp]`, `&name`,
the data directives `DU8`/`DU32`, `USE16`/`USE32` segments, macros, labels, and any write to
`rsp` or `rbp`, because the frame this backend builds lives there. That last rule is the one
that keeps a block from corrupting a function silently. `probes/l87.HC` holds a block of this
subset with its C twin: the twin checks that the surrounding code still answers the way it did,
which is all a C twin can say about an asm block, and the block itself is checked by GNU `as`
accepting the assembly and by the program running.

Stage two is memory. An operand may be `[rax]`, `[rax+rdx]`, the TempleOS order `16[RSP]` and
`-8[RBP]` (rewritten to `[rbp-8]`, which is what GNU as wants), `&name` for an address (written
`offset name`), and a size keyword - `U8`/`U16`/`U32`/`U64`, or `BYTE`/`WORD`/`DWORD`/`QWORD` -
which becomes `byte ptr`, `word ptr`, `dword ptr` or `qword ptr` on the memory operand. A bare
symbol carrying a size keyword is refused, because from the token alone this backend cannot tell
an address from the value at it, and a guess there would be a silently wrong load. `probes/l88.HC`
writes 7 through `&g` and `[RAX]`, reads it back, adds one and stores 8, so it prints 8 and exits
8 exactly like its C twin: this one measures the block's effect on the program, not just that the
assembly assembles.

Stage three is labels and jumps. `TOP::` inside a block becomes a label of that block's own, so
two functions can use the same name, and `JMP`/`JE`/`JNE`/`JZ`/`JNZ`/`JL`/`JLE`/`JG`/`JGE`/`JB`/
`JBE`/`JA`/`JAE` reach it; a jump to anything that is not a label in the same block is refused.
The label and the instruction after it share a line up to the next `;`, so the label comes off
the front and the line carries on - dropping the rest of that line silently lost the first
instruction of the loop body, and `probes/l89.HC` is what caught it: it counts to three in an asm
loop and prints `a=3 g=3` twice with its C twin, which is the kind of fault only a runtime probe
finds, because the assembly was still valid and the program still ran. What is still refused is what the corpus
mostly writes: The kernel code with `USE16` and `USE32` segments, data directives, TempleOS macros such as
`PUSH_C_REGS`, the numeric local labels `@@05`, and absolute hardware addresses. Each
stage of the assembler is measured the way the rest of this file is: the corpus count, the
probes, and a refusal that names what it could not write. The syntax itself is documented in the
corpus's own `Compiler/Asm*.HC`.

Stage four is the class field. The corpus writes a struct access in asm as the field's offset:
`MOV RAX,U64 CTask.rip[RSI]` in `Compiler/CMisc.HC`, `MOV RAX,U64 CDevGlbls.uncached_alias[RAX]`
in `Kernel/KInts.HC`, `MOV AX,CGDT.ds` in `Kernel/KStart32.HC`. So `Class.field` becomes the
offset the backend's own layout already computed, `Class.field[REG]` becomes `[reg+offset]`, a
difference between two fields (`CMemUsed.size-CMemUsed.start[RBX]`) stays the constant it is, and
`[&global.field]` becomes `[global+offset]`. A field the class does not have is refused by name,
and a global's field with no brackets is refused too, because from there this backend cannot tell
an address from the value at it. The offsets are this backend's own, not TempleOS's: the claim is
that the asm and the C in the same program agree about where a field is, and nothing here claims
to match the running kernel's layout. A field called `in` also had to be read by its text rather
than its token kind, since the lexer makes it a keyword and the corpus still writes it as a field.
`probes/l90.HC` reads a field through its offset, prints that offset, the distance between two
fields, a nested field and a global's field through `[&name]` - `b=42 off=8 gap=8 via=42 nest=63
byte=77` - exactly like its C twin built on `offsetof`. The corpus count does not move: 945
refusals and 392 of 507 files compiled, because the kernel files that write these operands also
write `USE16`, `DU32`, `LOCK` and `FS:`, and a block is refused at the first construct this
backend does not write. The probe sweep is 682 pass, 0 refused, 12 skipped, and the backend tests
are 159.

Stage five is the segment override. `MOV RSI,FS:CTask.addr[RSI]` and
`MOV RAX,FS:U64 CTask.last_except[RAX]` put the override before the size keyword, and
`PUSH U64 GS:CCPU.addr[RAX]` puts it after, so both orders are read and the override becomes the
`fs:`/`gs:` prefix GNU as wants inside the memory operand: `qword ptr gs:[rax+8]`,
`dword ptr fs:[0]`. A segment on an operand that does not read memory is refused, because the
prefix would say nothing. This is the one stage whose effect the probes cannot run: with no base
of our own to set, a `gs:` or `fs:` access faults in a user-space program - `probes/l91.HC` and
its C twin both segfaulted on it, identically - so that probe keeps the segment operands in
functions it never calls and proves what can be proved here, that they assemble and link and that
the rest of the program still prints `plain=41`. The corpus count does not move: 945 refusals and
392 of 507 files compiled, because a block is refused at its first unwritable construct and the
kernel files that use segments also write `USE16` and `DU32`. The probe sweep is 683 pass,
0 refused, 12 skipped, and the backend tests are 160.

Stage six is the line itself, and it is the stage that matters most, because until it landed no
corpus-shaped block was ever read. The lexer drops newlines, and the corpus writes one
instruction per line with no `;` anywhere, so a block arrived as a single statement whose second
word looked like an operand of the first: `MOV RAX,&g` followed by `MOV U64 [RAX],6` was one
instruction with five operands. The line now comes from the tokens' own positions, and a line
ending in a comma carries on, which is how the 23 operand lists the corpus wraps are written.
Every earlier stage was measured on probes and tests that separated their instructions with `;`,
which is why none of them caught this. With the lines read, the instruction table grew to what
`Compiler/OpCodes.DD` holds: TEST, ADC, SBB, the shifts and rotates, LEA, MOVZX/MOVSX, BT/BTS/
BTR/BTC, XCHG, MUL/IMUL/DIV/IDIV, CDQ/CQO, SHLD/SHRD, CMPXCHG, the SETcc family, LOOP/LOOPE/
LOOPNE, CLI/STI/CLD/STD/HLT/INT, IRET, RET, RET1, XLATB and LOCK, with `(least, most)` operand
counts because `IMUL` takes one, two or three and `RET` none or one. Three names are translated
because the table settles what they encode: `IRET` is 0xCF with REX.W, so it is `iretq`, `RETF` is
0xCB with no modifier, which long mode reads as `retfq`, and `RET1` is 0xC2 with a 16-bit
immediate, so it is `ret <imm>`; `SHL1`/`SHR1`/`SAL1` are the shift by one with the count left
out. `PUSHF`/`POPF`/`PUSHFD`/`POPFD` are refused: the table gives them the 32-bit operand size,
which in long mode is a 16-bit push, and this backend will not guess which the corpus means and
move the stack by the wrong number of bytes in silence. `LOCK` stands on its own line and GNU as
applies it to the instruction after it. The corpus count moves for the first time in six stages:
**943** refusals, down two, with 392 of 507 files still compiling - the blocks are now read line
by line and refused at the first construct this backend does not write, which is the honest
position to be in. `probes/l92.HC` has no `;` in its block at all and prints `work=166 shift1=12`
like its C twin, and the probe sweep is 684 pass, 0 refused, 12 skipped, with 161 backend tests.

Stage seven is the corpus's own label form. `@@05:` and `@@10:` reach the backend as three
tokens before the colon - `@`, `@`, `05` - because `@` is not a name character, and a jump names
its target the same way, so the name and the reference are read by one function. 419 of the
corpus's asm lines start with a label, which made this the largest single blocker left. Two
things had to be got right and both were caught by the ladder rather than by reading: a segment
override is `FS:` and a label is `FS::`, so a segment name with one colon is not a definition -
without that rule the pre-scan saw two `FS:` operands in one block as a label defined twice - and
`RET` written with no operand left an empty operand slice, because the splitter pushed the space
between the name and the end of the line as an operand. A name defined twice in one block is
refused, since every jump to it would be a guess. `probes/l93.HC` counts to four and back down
through two of these labels and prints `loop4=4 countdown=6` like its C twin. The corpus count
moves again: **942** refusals and **393** of 507 files compiled, one more file than before, with
the probe sweep at 685 pass, 0 refused, 12 skipped and 162 backend tests.

Stage eight is x87 and the repeated local label. The floating-point set is in: `FLD`, `FST`,
`FSTP`, `FILD`, `FIST`, `FISTP`, `FISTTP`, `FFREE`, `FLDCW`, `FNSTCW`, `FLDENV` and `FNSTENV` with
one operand; `FADD`, `FSUB`, `FSUBR`, `FMUL`, `FDIV`, `FDIVR`, `FCOM` and `FCOMP` with one or two;
the popping forms and `FCOMIP`/`FUCOMIP` with none or two; and the constants and stack
instructions with none. `ST0`..`ST7` become `st(0)`..`st(7)`, `FSTSW` on its own is the `ax` form
the table gives it, and the memory form of the arithmetic drops the `st(0)` GNU as will not write:
`FSUB ST0,U64 [RBX]` is `fsub qword ptr [rbx]`, which is the same instruction and the only
spelling gas accepts. `probes/l94.HC` multiplies and subtracts two doubles through the stack and
prints `z=-4.500000` like its C twin. The other half is the label: `Adam/Gr/GrAsm.HC` defines
`@@05:` twice in one block, so a definition is no longer unique - a jump reaches the first
definition after it, and the last one before it when the block has nothing after it, which is how
the corpus writes its loops. A line that begins with a label also starts a statement even after a
line that ended in a comma, because that is how GrAsm writes a wrapped operand list followed by
the label its jump reaches. The corpus count does not move - 942 refusals, 393 of 507 files - and
the reason is worth writing down: with the labels resolved, `GrAsm.HC` refuses at `the asm block
writes rbp`, because its functions build their own frame (`PUSH RBP; MOV RBP,RSP; ... POP RBP;
RET1 32`) and this backend refuses any block that touches the frame pointer it built. Letting a
block own its frame means a naked function, which is its own feature and not something to fake.
The probe sweep is 686 pass, 0 refused, 12 skipped, and the backend tests are 162.

Stage nine is the data directive. `DU8`, `DU16`, `DU32` and `DU64` put bytes into the middle of a
function, which is how the corpus keeps a table next to the code that reads it, and they become
`.byte`, `.word`, `.long` and `.quad`. The operands are the ones the corpus writes: integers, a
string (`DU8 "text",0` becomes the string's bytes, written out rather than handed to `.ascii`, so
no escape can be read two ways), `N DUP(0)` as `.zero N`, a symbol's address, a class field's
offset and a difference between two fields. A string in anything wider than a byte is refused, and
so is a non-zero fill, because neither has a meaning this backend can stand behind. A data operand
that names a label reaches it the way a jump does. `probes/l95.HC` jumps over a table of every
width and prints `table=5 field=8` like its C twin. The corpus count still does not move - 942
refusals, 393 of 507 files - and the files that write these directives are the boot sectors, which
reach `USE16` and the frame rule first. The probe sweep is 687 pass, 0 refused, 12 skipped, and the
backend tests are 163.

Stage ten is the naked function, and it is the first change here that touches how a function is
compiled rather than what an operand means. A body that is solely one `asm` block and that builds
its own frame - `PUSH RBP`, then `MOV RBP,RSP`, and a `POP RBP` after it - is written with no
prologue and no epilogue of this backend's. With one, the stack would be eight bytes off and the
block's own return would go into the frame pointer it had just popped. Only that shape counts: a
block that moves the stack some other way, `MOV RSP,5`, is still refused by the ordinary rule,
which is the one thing that keeps a block from destroying the stack under its own function.
`probes/l96.HC` calls a naked function with one argument, reads it from `rdi`, and prints
`v=42 g=42` like its C twin, so the call and the return are shown working rather than argued.
The argument convention is where this stops, and it is worth writing down exactly: `RET1 N`
returns and then drops N bytes of arguments, which is what TempleOS's own callers expect, while
the callers this backend writes pass their arguments in registers and pop nothing - so a naked
block that ends in `RET1 N` for a non-zero N is refused with that reason instead of being written
into a caller whose frame it would cut. That is now what `Adam/Gr/GrAsm.HC` hits: it got past the
frame rule and stops at `RET1 32`. Matching TempleOS's stack-argument convention would mean
changing how every call in this backend passes arguments, which is a decision about the whole
language and not a stage of the assembler. The corpus count is unchanged - 942 refusals, 393 of
507 files - the probe sweep is 688 pass, 0 refused, 12 skipped, and the backend tests are 164.

Stage eleven is that convention, kept to the callees that need it. A naked function whose block
ends in `RET1 N` with N eight bytes for every parameter it declares becomes an argument-dropping
callee: a direct call to it pushes the arguments - last one first, so the first lands at `rbp+16`,
which is `SF_ARG1` - the callee's own return takes them off, and the caller releases only the
alignment pad it pushed. Nothing else about calls changes. This is the corpus's own model rather
than an invention: `Compiler/CompilerA.HH:365-367` has `FSF_ARGPOP`/`FSF_NOARGPOP`, and
`Compiler/PrsExp.HC:572-584` pops the arguments in the caller only when the callee lacks
`Ff_RET1`/`Ff_ARGPOP`. `SF_ARG1` is `0x10`, `SF_ARG2` `0x18` and so on
(`Kernel/KernelA.HH:579-584`), and they are compiler-supplied constants, so an operand that names
one is now a displacement from rbp instead of a symbol the linker would fail on. Two limits are
refused rather than guessed: an argument that is not one eight-byte word (a class, or a float the
convention has no place for), and a callee whose `RET1 N` does not match its own parameter count.
An indirect call cannot reach one of these callees at all in this backend, because taking the
address of a function is refused here; if that changes, the indirect path has to refuse an
argument-dropping callee too, and that is written down so it is not discovered later.
`probes/l97.HC` calls a three-argument and a two-argument callee, keeps a local across both calls
so a broken rsp would show, and prints `x=6 y=30 g=6 keep=111` like its C twin; `abi.sh` stays
5/5. The corpus count still does not move - 942 refusals, 393 of 507 files - because
`Adam/Gr/GrAsm.HC` declares four parameters and returns with `RET1 32`, and its functions have
more than the one statement this stage can read, so it is refused for the shape rather than the
convention. The probe sweep is 689 pass, 0 refused, 12 skipped, and the backend tests are 166.

The address of one of those callees is refused, and that is the point where the convention could
have gone quietly wrong. The parser lane landed function-pointer typedefs the same hour, so
`fp = &add2; fp(4,5)` compiles now - and it would have handed the arguments over in registers
while `add2`'s `RET1 16` took sixteen bytes off a frame they were never put on. A call through a
pointer has no callee at the call site to know the convention from, so the name may not become an
address at all: `the address of \`add2\` is taken, and that function drops its own arguments`.

Stage twelve is the shape the corpus actually writes its assembly-only files in, which is not a
function at all. `Adam/Gr/GrAsm.HC` is one `asm { }` at file scope, 398 lines of it, with each
label a routine of its own - so a top-level block is emitted where it stands, with no frame of
this backend around it, and its labels keep their names and are exported (`.globl
_GR_UPDATE_LINE64`). Inside a function a label stays that block's own and is renamed, because two
functions may write the same one; at file scope the name is the symbol, so a duplicate there is
what the assembler will say it is. `RET1 N` is allowed in such a block when the label that ends in
it is one of the argument-dropping routines, which is decided from the signature the file
declares. `probes/l98.HC` is a top-level block with one exported routine, called with two
arguments, and it prints `x=9 g=9 keep=111` like its C twin.
What this does not yet reach is the last step of the corpus's own form: `_extern
_GR_UPDATE_LINE64 U0 GrUpdateLine64(...)` declares that the function `GrUpdateLine64` lives at the
label `_GR_UPDATE_LINE64`, and this backend does not read that mapping, so the label has no
parameter count and its `RET1 32` is still refused, and a call to the declared name would be a
call to a symbol nothing defines - a link error rather than a wrong program. That mapping is the
next stage, and until it lands `GrAsm.HC` and `GrTextBase.HC` are refused for the reason rather
than compiled. The corpus count stays at 942 refusals and 393 of 507 files, the probe sweep is 690
pass, 0 refused, 12 skipped, and the backend tests are 167.

The seventy-two `this member access needs a type the backend cannot resolve yet` refusals are
one name: every one of them reads a member of `DocPut`, the doc system's global, which the
running system supplies and the corpus never declares - `HOLYC_DEBUG_MEMBERS` prints `DocPut`
for all of them, and nothing else. That is a host name, not a type-resolution gap in the
backend.

Two small families of refusals left in the backend are TempleOS's own laxity, and both are
worth naming so nobody "fixes" them into a wrong answer. `Adam/Opt/Utils/Merge.HC` declares
`CDirEntry *tmpde;` and then writes `tmpde=MGFind(tmpde1,tmpde2);` where `MGFind` returns a
`CDirEntry` by value, and `Apps/X-Caliber/X-Caliber.HC` writes `tmpmi->target=TargetGet(tmpmi);`
the same way; assigning a class value to a pointer is not something the checker accepts, so the
backend refuses those nine constructs instead of writing a pointer to a temporary. The eight
`the address of a constant is not an address` refusals are the other side of the same coin:
`Bt(&tmpg->type,&SPf_SEL)` with `#define SPf_SEL 7`, and the line right after passes `SPf_SEL`
with no `&`, which says the `&` is the slip.

One trap came out of measuring this. A name in the class table is not the same as a class the
type system has: `KernelA.HH` writes `I64i union I64` and `I32i union I32`, so the table really
does hold an "I64" of several hundred bytes, and a test that only asked the table took `I64` for
a class - it read an `I32` field as a class value and refused two initialisers in
`Demo/GlblVars.HC` that had compiled before. A built-in name is never a class, and the guard is
one function now. With it the project's refusals are 951, the same as before this work, and the
counts above are read from the tool on this commit. The probe sweep is 681 pass, 0 fail, 12
skipped, the codegen tests are 158, the examples are 125, and the compiled count is 392.
`scripts/diffgen.py` grew four shapes: one for the same seam - an array of classes from calls, a
class local whose fields come from calls, and an array only partly filled - one for a field
assigned inside a `while` condition beside a compound assignment on a field through a call,
where a value stays on the stack while a call runs, one for a class value from a conditional
whose branches are calls, handed to a function that takes a class, next to a compound assignment
on a field reached through an array index that is itself a call, and one for a class local
started in a `for` initialiser with a `do`/`while` inside the body whose condition assigns a
field through a call. 200 programs at seed 4242, 500 at seed 120000 and 400 at seed 20270102 all
agree with gcc line for line and on the exit code.

That refusal is why the compiled count fell from 392 to 340 when the bug was fixed:
fifty-two files had globals the backend was zeroing. A pointer slot now takes an address
as well as a number - a string literal, `&global`, or a function's name - so
`U8 *names[]={"one","two"}` and `I64 (*fn)(I64)=Twice` are data the assembler resolves,
and `examples/globptr.HC` exits 237 built either way. What is still refused in that class
is `$IB` sprite data, which needs DolDoc to run at compile time. In `holycpp files` that one
initialiser blocks nine of the 507 files by itself, and the shape is an array of pointers
holding sprites next to plain nulls:
`U8 *imgs[GT_ENTRIES_NUM]={NULL,NULL,NULL,$IB,"<NOT>",BI=1$,...}`, Apps/Logic/Logic.HC:72.

The size of that prize is measurable without taking it: a build that wrote a zero into every
global initialiser it cannot represent - the silent wrong answer this compiler refuses - takes
`holycpp files` from 359 compiled files to 392 and the project's refusals from 2,932 to 2,892.
So thirty-three files wait on sprite data and the handful of other initialisers that are not
constants, and `$IB` is the largest piece of work left that is not a host name or a merge
artifact. The measurement is in this paragraph because the change itself is not in the tree.

That prize cannot be taken from this corpus either: the sprite bytes are not in the mirror's
text. `$SP,"",BI=1$` in Apps/Logic/Logic.HC:17 and `$SP,"<1>",BI=1$` in Adam/WallPaper.HC:121
are followed by blank lines and nothing else - `od -c` on both shows the `$SP` line, a newline
and three more newlines. The payload lives in the file system's document store, not in the
`.HC` file as text, so `$IB` support would have nothing here to encode. Thirty-three files
wait on data this mirror does not carry, which is why that work is not started.

Two of the fixes above are held by a test as well as by an example: the parser test
`an_unnamed_union_with_a_declarator_becomes_a_field` reads `class D{I64 a; union{I64 w;} u;};`
and asserts that `D` has the fields `a` and `u`, that `u`'s type is `D.u`, and that the unnamed
type is registered under that name; the backend test `a_global_pointer_set_to_null_is_a_zero`
compiles `M *ode=NULL;` and asserts the slot is written as `.quad 0` rather than refused.
`a_string_in_a_global_class_instance_is_written_as_bytes` holds the text-in-a-field fix and
`a_field_read_off_a_call_that_returns_a_class_compiles` holds the temporary the return
registers are spilled into.

The compiler does not panic on broken input, and that was measured rather than assumed: 957
malformed sources - the mirror truncated at five points in each of 120 files, five random
byte substitutions in eighty more, and forty demo files truncated four ways - produced no
panic and no hang, and the whole set ran in a few seconds. Each one either reported an error
or compiled the part it could still see: a file cut in the middle of an `#include` reports the
include as missing and writes what is left, which is the same rule the compiler applies to a
header it cannot find at all.
The compiled count stayed at
340 then, because those files refuse other constructs too; the project's backend refusals
fell from 2,966 to 2,963.

A global pointer initialised to `NULL` is data now. `CMathODE *ode=NULL;` is the first line
of thirteen files in the mirror, and every one of them was refused over it: the slot path
took a string literal, `&global` or a function's name, and `NULL` fell through to the
constant folder, which has no value for it. A null pointer is zero, and writing that zero is
not the silent wrong answer the path exists to avoid. Measured: the compiled count goes from
345 to 359, the project's backend refusals from 2,950 to 2,932, the assembled files from 345
to 359 with none refused, and the tests, the examples and the probe sweep are unchanged.
`examples/globalnull.HC`, gcc-verified at 42.

A global class instance takes its text the same way a table of rows does. `class N{U8 name[8];
I64 v;}; N gn={"abc",5};` was refused as a value that is not a constant, because the row walk
that writes a string into a byte field ran only for an array of classes, not for one instance
of one. On the mirror nothing moves - no file uses that shape - but two of the hand-written
probes did, so the probe sweep goes from 565 pass and 8 refusals to 567 and 6, and the
ladder stays at 359 compiled, 2,932 refusals, 359 assembled. `examples/classstr.HC`,
gcc-verified at 42.

A field read straight off a call that returns a class works too: `mk().x` was refused with
"this class value needs a variable, a field, an element or a call that returns one" whenever
the class was sixteen bytes or less, because only a class returned through memory had a
temporary to point at. The two words a small class comes back in are now spilled into a
temporary the caller owns and the field is read from there. The mirror does not move - no
file in it reads a field off a call - but three probes do, so the probe sweep goes from 567
pass and 6 refusals to 570 and 3, and the ladder stays at 359 compiled, 2,932 refusals and
359 assembled. `examples/callmember.HC`, gcc-verified at 42.

A pointer to a pointer is one of the shapes the probe sweep has covered for a long time and
the examples did not: `I64 **pp=&p` holds the address of a pointer variable, `**pp` reads the
value two dereferences away and writing through it writes the variable the inner pointer
names. `examples/doubleptr.HC`, gcc-verified at 42, pins it next to a pointer difference
taken through a function that returns its argument.

The integer rules a wrong backend gets silently wrong are pinned by `examples/intsem.HC`,
gcc-verified at 92: `-7/2` is -3, `-7%2` is -1, `7/-2` is -3, `-8>>1` is -4, `(I64)-2.7`
truncates toward zero to -2, `0xFFFFFFFFFFFFFFFF/2` is the largest signed value, and a
`U8` holding 200 plus a `U8` holding 100 is 300 because both are promoted before the add.
Each answer is one point of the exit code, so a logical shift or an unsigned divide where a
signed one belongs changes it.

An unnamed union or class that carries a declarator is a member of its own now.
`class D{I64 a; union{I64 w; U8 b[8];} u;};` was read as an anonymous union whose fields the
class takes over, so `d.u` named no field at all and the file was refused with "this member
access needs a type"; the declarator came back as a top-level declaration instead. The unnamed
type is registered under a name of its own (`D.u`) and the member points at it, so its fields
overlap inside the member the way C says they do. The mirror does not move - TempleOS writes
its anonymous unions without a declarator - but three probes do, and the probe sweep now has
nothing left to refuse: 573 pass, 0 refusals, and 13 skipped because they have no C twin. The
ladder stays at 359 compiled, 2,932 refusals and 359 assembled. `examples/anonunion.HC`,
gcc-verified at 42.

A variable may share a class's name, and a statement that assigns to it is an assignment.
`class C{...}; I64 main(){ I64 C; C=2; return C+40; }` was refused with "expected an
expression, found \"=\"" because a statement that begins with a name the parser knows as a type
was read as a declaration of that type. A name in type position starts a declaration only
when a declarator can follow - another name, a `*`, or a `(` - so `C x;` and `C *p;` still
declare, and `C=2;` assigns. The mirror does not move: 359 compiled, 2,932 refusals, 359
assembled, and the probe sweep stays at 573 pass and 0 refusals. The parser test
`a_statement_that_assigns_to_a_name_that_is_also_a_class` holds it, and
`examples/classname.HC` is gcc-verified at 42.

A function can return a function pointer. `I64 (*Pick())(I64) { return Twice; }` puts the
name's own parameter list inside the declarator's parens, then the signature of what it
returns; the declarator path only knew the variable form and stopped at the name's `(` with
"expected ), found (". The name's parameter list now makes it a function whose return type is
the pointer-to-function, and the trailing signature is skipped the way the variable form
already skipped it. The mirror does not move (359 compiled, 2,932 refusals, 359 assembled), the
probe sweep stays at 573 pass and 0 refusals, and `Pick()(21)`, `Apply(Pick(),21)` and
`I64 (*p)(I64)=Pick()` all answer 42. `examples/fnretptr.HC`, gcc-verified at 42.

Two backend tests pin the class layout to C's rules, because a wrong offset is a silent
wrong answer nobody looks for: `class_layout_pads_a_field_to_its_alignment` asserts that
`class A{U8 b; I64 v;};` is 16 bytes with `v` at 8, and `a_field_offset_follows_the_padding`
asserts that `offset(A.v)` is that same 8. A probe of four classes - a byte before an `I64`,
a `F64` in the middle, a class nested in a class with a trailing `I64`, and a `U8[3]` before an
`I64` and a `U16` - agrees with gcc on every `sizeof` and every offset.

Two silent wrong answers turned up while proving the pointer shapes. A global pointer used
as a value was taken as its own address, so `*pg` returned the pointer instead of what it
points at: a global's storage was reached with `lea` whatever its type, and a pointer
variable is a load. And an index into an array of pointers stepped one byte instead of
eight, because dropping an array dimension also dropped the pointer count, so `names[1]`
landed inside `names[0]` and every read through it was a neighbour's bytes. Both are in
`examples/globptr.HC`, gcc-verified. The third came from the same probe: an array of
classes passed to a pointer parameter counted its element's two registers as two
arguments, so `Sum(t,2)` handed the callee the first two fields of `t[0]` instead of the
array's address, and every read through the parameter went off into memory that was not
there. An array argument now passes one word, its address, which is
`examples/classparam.HC`, gcc-verified at 42. The fourth was the same probe one level
down: `P *arr[2]` was given a single pointer's eight bytes of frame instead of one per
element, so `arr[1]` wrote over the variable declared before it and read that variable's
first field back. An array of pointers is now one pointer per element, in the frame and
in the data; `examples/ptrarray.HC` is gcc-verified at 42.

A local initialiser list in braces was refused outright, while the brace-less form
worked: `I64 a[3]={1,2,3};` and `P t[2]={1,2,3,4};` now store the values the global
emitter folds into the frame slot, and `examples/localinit.HC` exits 61 built either way.

`sizeof` of a pointer was the size of what it points at, because the class table was
asked before the pointer was looked at: `sizeof(P)+sizeof(p)` read 32 where gcc reads 24.
A pointer is eight bytes whatever it points at.

Two more silent wrong answers came out of the same batch. Copying a class of nine to
sixteen bytes read only the first word and stored the second register unloaded, so `b=a`
gave a `b` whose first field was right and whose second was whatever the last instruction
left behind: `examples/classcopy.HC`, gcc-verified at 42. And `U8 s[4]="abc";` stored the
address of the text instead of the text, leaving the array uninitialised so `s[i]` read a
byte of the pointer: `examples/strinit.HC`, gcc-verified at 99.

Pointer arithmetic looked only at `pointers`, so an array name did not decay: `t+1` on
`P t[2]` added one byte instead of one class, and the store through the result landed
inside `t[0]` while the read looked at `t[1]`. An array name now steps one element,
`examples/arrayarith.HC`, gcc-verified at 42.

A two-dimension array of pointers was the same mistake in the other direction: the
second index loaded the pointer sitting in `grid[1][0]` and stepped from that value
instead of taking the address of the slot, so `P *grid[2][2]; grid[1][1]=&b;` wrote into
memory the program never owned and the read crashed. An array base gives its element's
address; only a pointer base is loaded. `examples/gridptr.HC`, gcc-verified at 42.

A float next to an integer was read as a bit pattern: `y*12` put 12's bits in the
register and multiplied them as a double, and `I64 i=x;` kept the double's bits instead
of the number, so a program that should answer 36 answered 0. An assignment and an
operation now convert across the boundary, and a value whose type is not known is left
alone rather than converted twice. `examples/floatmix.HC`, gcc-verified at 36.

`a ? b : c` used to be refused by the backend ("a conditional is not supported"), which
is a gap rather than a wrong answer but a gap in a language feature the plan keeps. It
is now a branch that leaves one of the two values in rax, nested and in an initialiser
as well as in a return: `examples/ternary.HC`, gcc-verified at 42.

A name gas reads as one of its own words is emitted with an `hc_` prefix, at the
definition and at every use: a function called `Eq` produced `invalid use of operator
"Eq"` and the file never assembled, which is the same failure `dx` had as a register
name. `examples/keyword.HC`, gcc-verified at 42.

`sizeof` of an array of classes asked the class table first and answered one element:
`P t[3]` gave 16 where gcc gives 48, so a loop sized by `sizeof` walked a third of the
way. An array is its whole length, class element or not: `examples/sizeofarr.HC`,
gcc-verified at 80.

A 32-bit operation now happens at 32 bits. `U32 a=4000000000,b=1000000000; I64 c=a+b;`
kept five billion where C wraps to 705032704, and an `I32` sum did not wrap to a
negative at all; the result of an operation whose wider side is `I32` or `U32` is cut
back to that width before anything wider reads it. `examples/wrap32.HC` is gcc-verified
at 182, and the same change made the earlier `I32` overflow probe agree with gcc for the
first time.

An array of function pointers, `I64 (*t[2])(I64,I64)`, was a parse error: the declarator
read the name inside the parentheses and the signature after them, and stopped at the
brackets. A dispatch table is ordinary TempleOS code, so the brackets are read as
dimensions of the pointer and the table is called through like any other:
`examples/fnptrtable.HC`, gcc-verified at 42.

A four-byte load is signed or unsigned by its own type, not by its width. `U32 v=4000000000;`
read back through a sign extension became -294967296, so a switch on it matched no case
and a comparison against a large constant was false; a `U32` field, a `U32` global and a
dereference all take their extension from the type now. `examples/u32load.HC`,
gcc-verified at 42.

A cast to a pointer of a class was a parse error: `(A *)&b` only worked when the name
was a built-in type, so the shape that reads a prefix of a class - what TempleOS does
with its linked lists - could not be written at all. A name the parser knows as a type,
followed by a star and a close parenthesis, is a cast; a name it does not know stays a
parenthesised expression, so `(i)*2` is still a multiplication.
`examples/castptr.HC`, gcc-verified at 42.

A class of more than sixteen bytes returned through a function pointer was refused
outright ("a class of 24 bytes cannot be assigned from a single value"). The indirect
call now takes the hidden pointer in rdi the way a direct call does, and the return type
comes from what the function pointer points at, so `Big (*f)(I64)=Make; t[1]=f(7);` is a
call like any other: `examples/fnptrret.HC`, gcc-verified at 42.

`p+=2` on a pointer moves two elements, not two bytes. The compound path added the number
as it stood, so `p+=2` on an `I64 *` landed inside the first element and read a zero where
the third value was; the step is scaled by the element now, `examples/ptrstep.HC`,
gcc-verified at 42.

An unsigned value went through a signed divide, a signed right shift and a signed
compare. `U64 u=0; u--; u/3` came out 0, because -1/3 is 0, where the true quotient is
6148914691236517205; `(U64)-1>0` was false; and `u>>63` gave -1 instead of 1. Division now
zeroes rdx and uses `div` for an unsigned pair, the right shift uses `shr`, and the
comparison uses the unsigned set (`seta`, `setb` and their kin), each decided by the
operand types the way C decides them - `U64` against a signed side wins, a narrow unsigned
next to an `I64` widens to signed. `examples/udiv.HC`, gcc-verified at 42.

`q-p` on two pointers is a count of elements, and it kept the pointer type, so a constant
added to that count was scaled by the element size a second time: `(p-q)+2` was 19 where 5
was right, and `(p-q)*10+2` was 46 where 32 was right. The difference now has the integer
type it is. `examples/ptrdiffscale.HC`, gcc-verified at 32.

`&&` and `||` evaluated both sides. C does not: the right side is skipped when the left
one already decides the answer, and evaluating it ran whatever side effect it carried -
`0 && (n=5)` left `n` at 5, and `1 || (m=5)` did the same. Both are branches now, with the
right side behind a jump, `examples/shortcircuit.HC`, gcc-verified at 42.

A compound step on a float was integer arithmetic. `s+=0.5` added the bits of 0.5 to the
bits of `s`, so the first step looked right only because `0.0` is all zeros and the second
answered 0 where 2.0 was right; the float shapes now use `addsd`, `subsd`, `mulsd`, `divsd`
and the float remainder, and an integer on the right is converted first.
`examples/floatstep.HC`, gcc-verified at 42.

A `U8 *` global whose initialiser is a string wrote the text into the pointer's own
eight-byte slot instead of storing the address of the text, and a string longer than eight
characters was refused outright with "the text is longer than the object". The slot takes
the address now, which is what a pointer global means: four files that were refused for
this compile, the compiled count went from 340 to 344, and the project's backend refusals
fell from 2,963 to 2,953. `examples/strglobal.HC`, gcc-verified at 42.

An array member used as a value was loaded instead of addressed. A struct's `I64 v[3]`
member handed to a function passed its first eight bytes as if they were an address, so
`Sum(s.v,3)` read garbage - a segfault here, a plausible number elsewhere. It decays to its
address now, the way an array name does. `examples/memberarray.HC`, gcc-verified at 42.

A local that started from a call returning a class of nine to sixteen bytes stored only
`rax`, so the second half of the value stayed zero: `S t=Make(40)` gave `t.v[0]=40` and
`t.v[1]=0` where 2 was right. Both words are stored now, the same pair the assignment path
already used. `examples/classinit.HC`, gcc-verified at 42.

`U8 s[]="hi there";` was given one word of frame whatever its text, so the terminator was
written past the slot - `[rbp0]`, which the assembler read as a symbol and the linker could
not find. An unsized array of bytes is now as long as its text plus the terminator.
`examples/localstring.HC`, gcc-verified at 42.

`t+1` on an array of classes kept the array's type instead of becoming a pointer to an
element, so `(t+1)->v` was refused with "-> needs a pointer" - the shape a struct array is
normally walked with. A pointer sum now has a pointer type. `examples/elementptr.HC`,
gcc-verified at 42.

A narrow value was stored and loaded as a whole word, so a `U8`, `U16`, `U32` or `I32`
local kept an older value in the upper bytes of its slot. Three silent wrong answers came
from that one habit: `U8 b=-1;` compared unequal to 255, `I32 i=2147483647; i=i+1;` looked
positive instead of wrapping, and `U32 u=0x1FFFFFFFF;` kept the bit above its 32nd. Locals
are now read and written at their declared width, with the load's sign extension chosen by
the type. `examples/widths.HC`, gcc-verified at 42.

A two-byte value was read and written as a whole word wherever it was not a local: a
`U16` field and a `U16` global both kept the bits above their sixteenth, so `h+=1` on
65535 stayed 65536 instead of wrapping to zero, and a signed `I16` read back as a large
positive number. Every width is handled now, with the sign extension chosen by the type.
A function that promises a narrow value cuts it to that width on the way out as well:
`U8 Narrow(){return -1;}` used to leave -1 in rax, which the caller compared against 255
and answered no. `examples/wordwidth.HC`, gcc-verified at 42.

A local class started from braces was refused with "an initializer list is not supported
by the backend yet", although the global emitter had folded the same shape all along. A
class of words, a class with an array member, a class inside a class and an array of
classes all start from braces now, written into the frame slot with the values the global
path already computes; the project's backend refusals fell from 2,953 to 2,951.
`examples/braceinit.HC`, gcc-verified at 42.

`I64 Sum(I64 a[3])` and `U8 Fill(U8 s[])` are C's way of writing a pointer parameter, and
the parser stopped at the bracket, so a C-style prototype could not be written at all. The
dimensions are read and dropped, and the parameter is a pointer to the element.
`examples/arrayparam.HC`, gcc-verified at 42.

A parameter of more than one dimension was refused by name, because that is a pointer to a
row and the type model had no way to say so; dropping the later dimensions instead would
index with the wrong stride and read the wrong element without a word of warning. Only the
first dimension decays now, and the rest stay with the pointee: `I64 sum(I64 m[2][3])`
steps twenty-four bytes for `i` and eight for `j`, and `I64 m[][3]` says the same with the
outer length left out. A row of classes steps by the class size times the row length
(forty-eight bytes for `P m[2][3]` with a sixteen-byte `P`). `examples/matrixparam.HC`,
gcc-verified at 42, covers numbers and classes.

A table of text is rows of bytes, and folding a string as a value refused the whole
initialiser: `U8 names[2][8]={"abc","de"}` would not compile, locally or as a global. Each
string now starts its row, which is how TempleOS writes its name tables, and a row that
holds text and numbers together works too - `class S{U8 n[4]; I64 k;};
S g[2]={{"ab",1},{"cd",2}};` walks the flattened values a row's worth of fields at a time.
One more file of the corpus compiles because of it, the compiled count went from 344 to
345, and the project's backend refusals fell from 2,951 to 2,950.
`examples/texttable.HC`, gcc-verified at 42.

A long chain of operators is a deep tree, and the backend walks it by recursion: five
thousand `+` terms overflowed the default stack and killed the compiler with "has
overflowed its stack" instead of compiling the file. The work now runs on a thread with a
512 MB stack, which is what a batch compiler should do; the same five-thousand-term
program compiles and answers 137 (5001 mod 256), and two thousand nested parentheses are
fine. Fifty thousand terms is still slow enough to be worth avoiding - it did not finish in
two minutes - so the depth is bounded by patience, not by a crash.

Conditional compilation used to be the one place where the honest answer was missing: the
directives were dropped like any other directive, so both arms of a conditional block were
compiled and only the linker noticed. `#ifdef`, `#ifndef`, `#if`, `#elif`, `#else`, `#endif`
and `#undef` now choose which tokens exist at all, before any macro is expanded, so the
untaken arm never reaches the parser. `#if` works out a constant expression: numbers,
`defined NAME`, `!`, `~`, unary minus, comparisons, `&&`, `||`, parentheses, and macro
bodies pasted in first, so `#if MAKE_DBG` with `#define MAKE_DBG 0` is false and
`#if mp_cnt>1` is false at compile time, where C would also read the variable as zero. An
expression this compiler cannot work out - `__CMD_LINE__` pastes a `#exe{}` block - keeps
its arm rather than dropping code the file meant to compile.

A bare `#endif` that closes nothing is ignored instead of refused, and that is not
laziness: the mirror has one on line 2807 of `Kernel/KernelA.HH`, a header every file is
compiled against, and refusing it took the corpus from 345 compiled files to 104, measured.
The mirror barely exercises any of this - ten `#if` lines, three `#else`, one `#ifdef`, all
now resolved - so the pass is held by four tests (`#ifdef`/`#else`, `#if` of a macro whose
body is zero, `#elif` picking one arm of three, a stray `#endif`) plus seven probes run
against gcc, from a conditional with no name defined to nested conditionals and `#elif`
with `defined`: `ar1`-`ar11` answer 42 on both compilers.

An enum constant is a number, and it used to be a name the backend had never heard of:
`enum {A=40,B=2}; return A+B;` was refused, so the one shape HolyC uses for a named
constant without storage did not compile. The parser now keeps each variant's value
instead of throwing it away, a variant with no initialiser counts on from the one before it
as in C, and `1<<4` is folded by the same evaluator that reads `#if`; the backend turns the
name into `mov rax, 40` with no load and no storage. `case RED:` and `I64 a[B*20]` use the
same numbers, and five probes agree with gcc: `r13`-`r17` all answer 42 or the value gcc
does.

Folding the bound of an array turned up a silent wrong answer that had nothing to do with
enums: only a bare literal was read as a length, so `I64 a[2*3]` was one slot - sixteen
bytes of stack - and the program wrote five elements past it. `I64 a[B*20]` was one slot
too. Both are folded in the parser now (`2*3` is 48 bytes, `B*20` is 6560), a bound the
parser still cannot work out keeps meaning one element, and gcc agrees on every case.

A parameter that is a pointer to a row had the same parser hole as the declaration, one
pass later: `I64 pick(I64 (*m)[3])` reached the function-pointer parameter branch, which
expects a signature after the `)`, so the prototype stopped at the `[` and a C-style
prototype for a two-dimensional array could not be written at all. The brackets after the
parens now set the pointee's dimensions, and `m[i][j]` indexes a row of the caller's array.
`examples/rowparam.HC`, gcc-verified at 42.

A typedef name is a type, and the backend did not know that: `sizeof(MyInt)` was refused
with "sizeof of this expression needs a type the backend cannot resolve yet", and a variable
of a typedef'd class had no fields at all - `typedef P P2; P2 v; v.x` answered "P2 has no
field x". The typedefs of a program are recorded now, a chain of them is followed, a
typedef that adds pointers or dimensions keeps them (`typedef U8 *Str;` makes `Str *p` a
`U8 **`), and the size, the field lookup and the class table all resolve through the name.
`examples/typedefs.HC`, gcc-verified at 42.

A literal too large for the signed range was read as zero, silently: `parse_int` asked
`i64::from_str_radix`, which fails on `0xFFFFFFFFFFFFFFFF`, and the caller's `unwrap_or(0)`
turned the failure into a zero. `U64 v=0xFFFFFFFFFFFFFFFF; v=v+2;` answered 2 where the
unsigned wrap gives 1, and a global initialised with that constant held 0. The literal is
now read as a `u64` and wrapped to the signed range, which is what C does: `v+2` is 1,
`0x8000000000000000 + 0x8000000000000000` is 0, and `9223372036854775807+1` is that same
bit pattern. `examples/u64wrap.HC`, gcc-verified at 42.

The gaps above are held by a test, not only by this paragraph:
`the_known_gaps_are_refused_and_not_answered_wrong` compiles an anonymous struct in a
union and asserts that it is refused, and holds the enum constant, the two-dimensional
parameter and the pointer to an array that used to be on that list, now answered. A gap
that starts answering wrong instead of refusing turns the suite red.

A pointer to a row of a two-dimensional array was one of those gaps, and it was a parse
error rather than a refusal: `I64 (*p)[3]` reached the function-pointer declarator, which
expects a signature after the `)`, so the file stopped at the `[`. The brackets after the
parens now say what `p` points at, which is the row the type model already carries for
parameters and for `*(a+1)`: `p=&t[1]` takes the row's address and `(*p)[i]` indexes it.
`&t` on an array keeps the array's dimensions with the pointer for the same reason.
`examples/rowptr.HC`, gcc-verified at 42.

Three of the files the backend still refuses are refused for a reason worth naming: they
ask for the address of a constant. `SpriteSideBar.HC` writes `Bt(&tmpg->type,&SPf_SEL)`
with `#define SPf_SEL 7` - and the statement right after it passes `SPf_SEL` with no `&` -
while `DocForm.HC` and `MakeDoc.HC` do the same with `DOCEf_DFT_LEN`, which is 60. TempleOS
accepts that and hands over the address of a temporary, which is not the bit index anyone
meant, so this compiler refuses it and says "the address of a constant is not an address"
rather than reproducing the slip.

One family of refusals is not a gap at all: a value that only exists when the program runs.
`Demo/AcctExample/TOS/TOSDistro.HC:21` writes `In(TOS_CFG);`, and `TOS_CFG` is a `#define` in
`Demo/AcctExample/TOS/TOSCfg.HC:54` that lays a string literal next to `CFG_RAM_DRVS`,
`CFG_DVD_DRVS`, `CFG_HARD_DRVS` and `CFG_DSK_CACHE`. Those names are not `#define`s either: the
same file makes them with `DefinePrint(...)` inside a `switch (INS_REG_MACHINE_NUM)`, and
`INS_REG_MACHINE_NUM` is written into the registry while the program runs, so the switch has no
answer at compile time and the text the names stand for does not exist yet. The backend says
"concatenated text is not supported by the backend yet" - eighteen times across the tree, twice
for that file alone - and that is the honest answer, the same one `TreeCheckers` gets for
`PopUpRangeI64`. A compiler that guessed a branch of a runtime switch would be inventing the
program it was handed.

The `asm` blocks are refused for a reason worth writing down as a measurement rather than a
shrug. Forty files in the mirror carry `asm {}`, forty-seven blocks in all. Handing each block to
gcc with the three things gcc rejects for syntax fixed - `NAME::` to `NAME:`, `disp[REG]` to
`[REG+disp]`, `@@05` to `.Lasm05` - leaves **one** file that assembles: `Compiler/PrsStmt.HC`.
The rest are TempleOS assembler, not x86: `SF_ARG[RBP+1]` in six files, `use16`/`use32`/`use64`
in six, `DU8`/`DU32`/`DU64` in six, `IMPORT`/`EXPORT` in two, `PUSH_C_REGS` in two, the `shl1`
pseudo-instruction in three, `align 16,OC_NOP` in two, plus `ret1 8`, a `pushf` with a suffix, and
operands like `Sin(1.0)*0x100000000`. A pass-through that wrote those out verbatim would produce
assemblies gcc refuses, which is worse than a refusal that says so.

A signed byte field is read with a sign. `class T{I8 a;}` holds -1 as 0xff, and reading it back
with a zero extension printed 255 where gcc prints -1 - through the field, through an index, and
through a pointer (`I8 *p=&t.a; *p`). The two-byte and four-byte loads already chose the
extension by the type; the one-byte path always zero-extended, in four places. `probes/
signedbytefield.HC` holds the case with its C twin.

A class declaration loads both words of a class value. `F g=f;` with a class of nine to sixteen
bytes stored rax and rdx, but only the first word was ever loaded, so `g`'s second half came out
as whatever rdx held: `g.b` printed 0.000000 where gcc prints 2.250000. Through a call it was
already right, because a call leaves both words in rax:rdx; the declaration path was the one that
never asked. `probes/classinitcopy.HC` holds the case with its C twin, and the probe sweep is
581 pass, 0 refused, 13 skipped.

A comparison against a NaN is false, like C. `ucomisd` sets ZF, PF and CF together for an
unordered pair, so `setb` and `sete` answered true: `nan==nan` printed 1 where C prints 0,
`nan!=nan` printed 0 where C prints 1, and `nan<1.0` printed 1 where C prints 0. The four
comparisons that would answer true for unordered consult the parity flag now; `seta` and `setae`
already answered false. `probes/nancompare.HC` holds the case with its C twin.

A call inside a binary expression keeps the stack aligned. `t = t + Row(5)` puts `t` on the stack
while `Row` runs, and the padding a call computes for the sixteen-byte boundary did not know that
slot was there: it padded a stack that had already moved by eight, and the `printf` inside `Row`
died on a `movaps` - a segfault with nothing said at compile time. Found by the stdlib lane, which
hit it in `fmt.HC`. The two pushes the arithmetic does (integer and float) are counted now.
`probes/callinbinary.HC` holds four variants with a C twin, and the probe sweep is 583 pass,
0 refused, 13 skipped.

A call inside a `printf` argument list is the same fault one level out, and it was still there.
`printf("%ld\n", run(6))` pushes the format, then evaluates `run`; the pushes a printf is holding
were not counted while its arguments were evaluated, so `run` was entered with `rsp` eight bytes
off sixteen and the `printf` inside `run` died on an aligned move - no output, exit 139, and
nothing said at compile time. Every word a printf holds is counted now, including its own pad
word, so a nested call pads against the stack it actually has. Found by a probe that puts a
switch, a class array, a double accumulator and a recursion in one program; `probes/l36.HC` holds
it with its C twin, and the sweep is 629 pass, 0 refused, 12 skipped.

Every one of those 359 files also assembles: `examples/assemble.sh` writes each file's
assembler out and hands it to gcc, which is a second witness for the word "compiled".
The script reads the compiler's summary from a file rather than through a pipe: `head -1`
closed the pipe while the compiler was still writing, and the run ended in a broken-pipe
abort after the count was printed - a program that dies mid-run is not a program whose
count you can trust.
That check found twelve files whose output gcc refused. `dx` is an ordinary global in
`Demo/Graphics/Bounce.HC` and a register name at the same time, so `lea rax, [rip+dx]`
is not an address the assembler accepts; a global whose name collides with a register is
now emitted as `hc_dx`. `Compiler/PrsExp.HC` writes `start:` twice inside one switch, and
two symbols with one name are not assembler, so each `label:` definition gets its own
number while a `goto` still finds the label before it.

`case:` with no value is not the default arm. It is one more than the case before it, and
zero when it is the first, which is what `Demo/NullCase.HC` says in a comment. Reading it
as `default` gave four arms of one switch the same label: the file compiled, assembled and
would have run the wrong arm.

`lock` takes one statement, with or without braces: `lock cnts.jiffies++;` is the same
modifier as `lock { ... }`, and reading it as a name left `lock` in the code as an
unknown identifier in three files.

A header outranks a source of the same name. TempleOS compiles one `.HC` at a time, so a
global written in a neighbouring source is not visible to its neighbours, and a header
anywhere in the tree is. `Demo/Games/Maze.HC` declares `U32 text[TEXT_ROWS][TEXT_COLS]`,
and that was hiding the kernel's `CTextGlbls text` from `CharDemo.HC` beside it, which
then reported `U32 has no field font`. Dropping sources from the tree altogether is not
the answer: it costs 10 type-checked files and 311 compiled ones, because HolyC sources
do include each other. `tests/prelude.rs` pins both halves of the rule.

The semantic pass collects classes, signatures and globals in one walk, then checks the
bodies in a second. It is deliberately quiet about names it has never seen, because a
TempleOS file is a fragment: `#include` brings in names this compiler does not expand
yet, and guessing that they are mistakes would make the checker useless. It reports only
what the file itself proves: a call to a function defined here with the wrong number of
arguments (defaults and varargs respected), a field a class defined here does not have,
`break` or `case` in the wrong place, two definitions of one function.

The parser is recursive descent with one token of lookahead, and it reports the first
thing it does not understand with a line and a column rather than skipping it. Six
shapes in real TempleOS code that no C parser would accept, each of which had to be
handled rather than worked around:

- a cast is written after the value: `*ptr(I64 *)` means `*(I64 *)ptr`.
- statements are legal at the top level and run at compile time, so an `if` outside any
  function is an item, not an error.
- `"value %d\n",x;` is a print statement, so a comma is an operator.
- bare assembly mnemonics stand alone in a body: `PUSHFD`, `CLI`, `POPFD`, and
  `WBINVD` on a line of its own with a comment after it and no semicolon, which
  `Kernel/MultiProc.HC` writes before a `*(...)` statement.
- `_extern CMP_TEMPLATES U32 x;` puts attribute names where a type would be.
- a `$...$` DolDoc command inside a string contains quotes, so a string scanner that
  stops at the next quote mangles the line.

Three things the TempleOS corpus taught the lexer, none of which a guess would have
found: TempleOS source is CP437, not UTF-8, so `.HC`/`.HH` fall back to CP437 while
`.HCP`/`.HCPP` must be UTF-8; a backslash before a newline continues the line, which is
how `#help_index` directives are written; and a legacy file ends at its first NUL
byte, because some `.HC` files carry binary sprite data after the code. With those
three rules, 25 of 25 randomly chosen files from the TempleOS mirror lex with zero
errors.

`corpus/` is the honesty check made runnable. `manifest.json` pins 25 files from the
TempleOS source mirror at one commit with a SHA-256 each, `fetch.py` downloads them and
refuses a file whose hash changed, and five small ASCII files are committed directly so
the test runs with no network. `holycpp corpus corpus/files` prints one summary line;
today it reads `lexed 25/25 files, 36502 tokens, 0 failed` and
`parsed 25/25 files, 406 items, 4894 statements, 0 failed`. The corpus is public domain,
which is why it can live here at all.

`bench/harness.py` is the measurement harness. Five programs with golden outputs,
three workflows each (cold build, warm rebuild after a one-line edit, timed runs),
peak RSS per child, medians, JSON receipts. A second mode generates a compile-time
scale ladder at 206, 35,700 and 1,045,000 lines.

The rule that gives the numbers their meaning: **every run must print the workload's
exact golden line.** If it does not, the run is a failure and its timing is thrown
away, so a fast wrong answer can never appear as a win.

The five programs are not vendored here. The harness fetches them from a pinned
commit of the published `anomalyco/blood-benchmarks` suite, so the comparison is
against a rival's own benchmark rather than one chosen to flatter us, and this
repository redistributes no third-party benchmark source. The TempleOS files under
`corpus/` are third-party in the other direction: public domain, unmodified, and named
in `NOTICE` rather than claimed.

## Written in Rust now, HolyC++ later

The compiler is Rust today and that is deliberate: the first job is to be correct and
fast against the C and Go baselines, and Rust gets there with a mature toolchain and no
new language to debug at the same time. The end state is a HolyC++ compiler written in
HolyC++, compiling itself, the way TempleOS compiled itself with its own compiler. That
step comes after the language is stable enough to express its own front end: the lexer
and parser are the first pieces to move, and each move is a milestone with a passing
conformance run, not a rewrite. Nothing in the design blocks it; the front end is
already split into a library (`compiler/src/lib.rs`) so the same code can be driven from
either side.

## Running it

```sh
cd compiler && cargo test
cargo run -- parse ../corpus/files/DocFile.HC
cargo run -- corpus ../corpus/files
cd bench
python3 harness.py                        # every installed language arm
python3 harness.py --arms c --workloads sieve
python3 harness.py --scale --rungs small,medium
```

A skipped arm is reported with its reason and never filled in with a guess. Adding an
arm is one entry in `ARMS`: a build command, a run command, a source path. The HolyC++
arm is already declared and waits for a compiler.

## First numbers (2026-12-30)

Host: 2 vCPU, 1.9 GiB RAM, Linux x86-64. Median of 3 runs. C is gcc 11.4 at `-O2`,
Go is 1.26.

| Arm | Workload | Cold build | Warm rebuild | Run |
|---|---|---|---|---|
| c | hello | 26.6 ms | 24.2 ms | 1.17 ms |
| c | sieve | 29.1 ms | 28.8 ms | 44.99 ms |
| c | mandelbrot | 30.6 ms | 28.8 ms | 198.82 ms |
| c | nbody | 52.7 ms | 56.4 ms | 230.93 ms |
| c | heapsort | 37.0 ms | 33.7 ms | 58.87 ms |
| go | sieve | 4294.1 ms | 114.2 ms | 43.59 ms |

Go's cold build includes rebuilding the standard library into an empty `GOCACHE`;
that is a cold-cache property, not a language property. Rust, Blood and Calx arms are
declared and skipped: their toolchains are not on that host. This is a sandbox, not
the target machine, so these are baselines for the harness, not a verdict.

Scale ladder, generated C: 206 lines checks in 7.3 ms using 11.4 MiB and builds in
27.7 ms; 35,700 lines checks in 95.3 ms using 46.6 MiB and builds in 828.5 ms. The
1,045,000-line rung is declared and not run, because 1.9 GiB of RAM and a single
million-line translation unit are not a real shape. A rung that was not run is written
as not run.

## The plan in short

Language: HolyC syntax and semantics kept, plus `continue`, `?:`, `typedef`,
function-like `#define`, UTF-8 identifiers, modules, `match`, `?` for errors, `&`/`&mut`,
`for x in`, f-strings, literals. Twelve new keywords at most.

Memory: `owned` by default, `shared`, `gc` (opt-in, `--no-gc` removes it), `arena`.
Memory safety is a requirement, not a feature, and `unsafe` is explicit and counted.

Compiler: our own backend, AOT and JIT from one front end, LLVM or Cranelift only as an
optional `-O2`. Compile speed and compiler memory are the wins we are chasing, and they
are lost the moment the optimiser becomes the default.

Devices: Android first, then macOS, then iOS by AOT only, plus Windows, Linux, the
browser through wasm64, and RISC-V.

Extensions: `.HCP` and `.HCPP` are the new defaults; `.HC` and `.HH` are accepted as
legacy and marked old-mode, so one toolchain serves both.

## Licence

All rights reserved for the work this project wrote: the compiler, the harness, the
corpus tooling and these documents. This repository is public so the work can be read;
no licence is granted to copy, modify, distribute or use it. See `LICENSE`.

That licence does not reach material the project did not write. The TempleOS files in
`corpus/` are public domain, written by Terry A. Davis, and are not relicensed here. The
benchmark programs are fetched at a pinned commit from an MIT-licensed suite and are
not distributed here. See `NOTICE`.

Copyright (c) 2026 Senelis_Durnelis.
