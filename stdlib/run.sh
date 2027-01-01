#!/bin/sh
# Build and run every stdlib test. A test returns 42 when every check inside it passed
# and 1 when one did not, so the exit code is the answer and nothing has to be read.
#
# Needs gcc and a built compiler:
#   cargo build --release --manifest-path ../compiler/Cargo.toml
#   ./run.sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
compiler=${COMPILER:-$here/../compiler/target/release/holycpp}
tmp=${TMPDIR:-/tmp}/holycpp-stdlib
mkdir -p "$tmp"
failed=0
count=0

if [ ! -x "$compiler" ]; then
  echo "no compiler at $compiler - build it first, or set COMPILER"
  exit 1
fi

for src in "$here"/tests/*.HC; do
  name=$(basename "$src" .HC)
  if ! "$compiler" build "$src" --include "$here" > "$tmp/$name.s" 2> "$tmp/$name.err"; then
    echo "FAIL $name: the compiler refused it"
    sed -n '1,3p' "$tmp/$name.err"
    failed=1
    continue
  fi
  if ! gcc -no-pie -o "$tmp/$name" "$tmp/$name.s" 2> "$tmp/$name.link"; then
    echo "FAIL $name: the assembler or linker refused it"
    sed -n '1,3p' "$tmp/$name.link"
    failed=1
    continue
  fi
  "$tmp/$name" > "$tmp/$name.out" 2>&1
  got=$?
  if [ "$got" = 42 ]; then
    count=$((count + 1))
    echo "ok   $name ($(wc -l < "$tmp/$name.out") checks)"
  else
    echo "FAIL $name: exit $got, expected 42"
    sed -n '1,6p' "$tmp/$name.out"
    failed=1
  fi
done

if [ "$failed" = 0 ]; then
  echo "all $count stdlib tests passed"
fi
exit "$failed"
