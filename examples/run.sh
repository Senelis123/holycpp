#!/bin/sh
# Build every example, link it, run it, and compare its exit code with the one
# listed here. The expected code is the program's answer: these files return the
# value they compute instead of printing it, so a wrong answer is a wrong exit.
#
# Needs gcc and a built compiler:
#   cargo build --release --manifest-path ../compiler/Cargo.toml
#   ./run.sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
compiler=${COMPILER:-$here/../compiler/target/release/holycpp}
tmp=${TMPDIR:-/tmp}/holycpp-examples
mkdir -p "$tmp"
failed=0
count=0

check() {
  name=$1
  want=$2
  if ! "$compiler" build "$here/$name.HC" > "$tmp/$name.s" 2> "$tmp/$name.err"; then
    echo "FAIL $name: the compiler refused it"
    sed -n '1,3p' "$tmp/$name.err"
    failed=1
    return
  fi
  if ! gcc -no-pie -o "$tmp/$name" "$tmp/$name.s" -lm 2> "$tmp/$name.link"; then
    echo "FAIL $name: the assembler or linker refused it"
    sed -n '1,3p' "$tmp/$name.link"
    failed=1
    return
  fi
  "$tmp/$name"
  got=$?
  if [ "$got" = "$want" ]; then
    count=$((count + 1))
    echo "ok   $name = $got"
  else
    echo "FAIL $name: got $got, expected $want"
    failed=1
  fi
}

check fib 88
check anonunion 42
check arrays 30
check structs 43
check switch 159
check floats 80
check hello 42
check compound 77
check args 81
check unions 2
check fnptr 42
check fnparam 49
check caserange 42
check steps 16
check pow 32
# The six below are the bug shapes found by reading the corpus, not invented
# exercises: a bare `case:`, one label name twice in a function, a global named
# after a register, two declarators on one line, inheritance with a union in the
# middle, and `sizeof` in an array dimension.
check barecase 63
check labels 13
check regname 15
check multidecl 12
check inherit 10
check sizeofconst 19
# The C ABI shapes: a class by value, a float argument, a class in the middle of the
# argument list, and a varargs call through HolyC's print statement.
check structarg 42
check floatarg 42
check mixedargs 42
check varargs 42
# Language edges found by probing the backend with small programs: a local array of a
# class (which used to get eight bytes of stack), pointer arithmetic on a class
# pointer, U8 and U16 fields, a nested call as an argument, division and modulo with
# negative operands, and shifts of a negative value.
check classarray 30
check ptrarith 50
check bytefields 226
check nested 42
check negdiv 42
check shifts 42
# A function that returns a class: nine to sixteen bytes come back in rax:rdx, and the
# assignment that receives them has to store both words.
check retclass 42
# The rest of the probing batch: a pointer difference in elements, a class among stack
# arguments, a call through a function pointer with a class argument, a class field that
# is a class, an array of classes inside a class, byte stores through a pointer, a
# switch on a U8, a for with a comma step, and do/while.
check ptrdiff 3
check manyargs 41
check fnptrclass 42
check nestedclass 10
check classarrayinclass 9
check bytestore 230
check u8switch 30
check commaloop 24
check dowhile 10
# Float and initialiser edges: an F32 carried as a double, float to integer truncation
# with a negative value, an array initialiser list, and a string walked by a pointer.
check f32 42
check ftrunc 42
check arrinit 6
check strwalk 5
# The closest thing here to running TempleOS code: a linked-list queue with insert and
# count, a bubble sort over an array through a pointer, a byte copy loop, a class passed
# in and returned by value, `goto` back to a label in a loop, and `continue` in a nested
# loop.
check passret 21
check queuesort 7
check bubblesort 42
check gotoloop 6
check nestedcont 26
check bytecopy 32
# The C ABI's memory class, and an index that steps a whole class: a twenty-four byte
# class passed and returned by value, and an array of classes indexed correctly.
check bigclass 109
check classidx 164
# Two dimensions: a grid of words and a grid of classes, indexed twice.
check grid 138
# A global's initialiser is data: a class, an array of words, a string with no
# length, a float and a partial list. These used to be written as zeros.
check globdata 170
# Values at file scope: a scalar, a byte array and a two-dimension array.
check globalinit 203
check globalnull 42
# A global that holds an address: a string literal, &g, a function's name, and an
# index into an array of pointers.
check globptr 237
# An array of classes passed to a pointer parameter, indexed in a loop.
check classparam 42
check classname 42
check classstr 42
# An array of pointers: one frame slot per element, and a field through each.
check ptrarray 42
# A local initialiser list in braces, over a class array and a word array.
check localinit 61
# A class of two words copied whole, and a string into a U8 array as bytes.
check classcopy 42
check strinit 99
# An array name decays to a pointer: `t+1` moves one class.
check arrayarith 42
# A two-dimension array of pointers, indexed twice.
check gridptr 42
# A float next to an integer: conversion on assignment and in arithmetic.
check floatmix 36
# A conditional expression, in a return and in an initialiser.
check ternary 42
# A function named `Eq`, which gas reads as its own operator.
check keyword 42
# sizeof of an array of classes and of an array of words.
check sizeofarr 80
# A 32-bit sum wraps at 32 bits, unsigned and signed.
check wrap32 182
# An array of function pointers, called through the table.
check fnptrtable 42
# A U32 field and a U32 global read back without a sign extension.
check u32load 42
# A cast to a pointer of a class, and a prefix read through it.
check enumconst 42
check rowstep 6
check matrixparam 42
check rowptr 42
check u64wrap 42
check typedefs 42
check rowparam 42
check f64math 42
check precedence 42
check floatret 42
check abi7 42
check arith 42
check defaultarg 42
check defaultlater 42
check holearg 42
check callmember 42
check castptr 42
# A class of more than sixteen bytes returned through a function pointer.
check fnptrret 42
check fnretptr 42
# A compound step on a pointer moves elements, not bytes.
check ptrstep 42
# The memory class in the rest of its shapes: passed and returned by one function, a
# class nested in a class, a seventh argument, and a call through a function pointer.
check bigswap 56
check bignest 200
check bigseven 36
check ifnbig 6
# A table of text: rows of bytes, and one class a row.
check texttable 42
# A C-style array parameter, with and without a length.
check arrayparam 42
# A local class started from braces, in its four shapes.
check braceinit 42
# A two-byte field, a two-byte global and a narrow return value keep their width.
check wordwidth 42
# A narrow local is read and written at its own width.
check widths 42
# `t+1` on an array of classes is a pointer to an element.
check elementptr 42
# A class of two words from a call, and a local byte array sized by its text.
check classinit 42
check localstring 42
# An array member used as a value decays to its address.
check memberarray 42
# A float compound step is float arithmetic, and a pointer global holds an address.
check floatstep 42
check strglobal 42
# `&&` and `||` do not evaluate the right side when the left one decides.
check shortcircuit 42
# An unsigned divide, shift and compare, and a pointer difference used as a count.
check udiv 42
check ptrdiffscale 32
# A field of a class a call returned, and a whole class copied through a pointer.
check bigfield 116
check derefbig 200
check doubleptr 42
# Signed division, modulo, right shift and a float-to-int cast on negatives, plus a
# byte pair that only sums to 300 if the bytes are promoted before the add.
check intsem 92
# A narrow cast truncates in an argument, in a sum and in a comparison, not only
# in a store: `(U8)540` is 28, `(U16)0x12345` is 0x2345, `(I8)-200` is 56.
check castnarrow 63
# The usual arithmetic conversions: `U32 u; I64 b; u-b` is a 64-bit signed
# subtraction, and a `U8` minus a `U16` is an int, not an unsigned 16-bit value.
check mixedwidth 63

# The stdlib examples: the first programs written against the library rather than
# against the compiler. Each expected code is an independent computation of the same
# answer - the sum of k*k for k<500 mod 251, the sum of the numbers in a line mod 256,
# a checksum of forty generated values sorted - so the program has to arrive at it
# itself. stdlib/verify.sh is the line-by-line check against gcc for the library.
check stdlib_map 246
check stdlib_text 137
check stdlib_queue 155
check stdlib_tokens 245
check stdlib_lex 193
check stdlib_fmt 140
check calc 64

if [ "$failed" = 0 ]; then
  echo "all $count examples passed"
fi
exit "$failed"
