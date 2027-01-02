#!/bin/sh
# Check the calling convention against gcc itself. Each pair is one program
# written twice - once in HolyC, once in C - and both are linked against the
# same gcc-compiled lib.c. The two runs must print the same lines, so gcc is
# the oracle: a shape this backend hands over in the wrong register shows up as
# a difference in the output, not as a number someone has to remember.
#
# Needs gcc and a built compiler:
#   cargo build --release --manifest-path ../compiler/Cargo.toml
#   ./abi.sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
compiler=${COMPILER:-$here/../compiler/target/release/holycpp}
tmp=${TMPDIR:-/tmp}/holycpp-abi
mkdir -p "$tmp"
failed=0
count=0

if ! gcc -w -c "$here/abi/lib.c" -o "$tmp/lib.o" 2> "$tmp/lib.err"; then
  echo "FAIL lib.c: gcc refused it"
  sed -n '1,3p' "$tmp/lib.err"
  exit 1
fi

for name in calls wide indirect small big; do
  if ! "$compiler" build "$here/abi/$name.HC" > "$tmp/$name.s" 2> "$tmp/$name.err"; then
    echo "FAIL $name: the compiler refused it"
    sed -n '1,3p' "$tmp/$name.err"
    failed=1
    continue
  fi
  if ! gcc -no-pie -o "$tmp/$name.holy" "$tmp/$name.s" "$tmp/lib.o" 2> "$tmp/$name.link"; then
    echo "FAIL $name: the assembler or linker refused it"
    sed -n '1,3p' "$tmp/$name.link"
    failed=1
    continue
  fi
  if ! gcc -w -no-pie -o "$tmp/$name.c" "$here/abi/${name}_c.c" "$tmp/lib.o" 2> "$tmp/$name.cerr"; then
    echo "FAIL $name: gcc refused the C twin"
    sed -n '1,3p' "$tmp/$name.cerr"
    failed=1
    continue
  fi
  "$tmp/$name.holy" > "$tmp/$name.holy.out" 2>&1
  "$tmp/$name.c" > "$tmp/$name.c.out" 2>&1
  if diff -u "$tmp/$name.c.out" "$tmp/$name.holy.out" > "$tmp/$name.diff" 2>&1; then
    count=$((count + 1))
    echo "ok   $name agrees with gcc ($(wc -l < "$tmp/$name.holy.out") lines)"
  else
    echo "FAIL $name: the two runs print different things"
    sed -n '1,12p' "$tmp/$name.diff"
    failed=1
  fi
done

if [ "$failed" = 0 ]; then
  echo "all $count ABI programs agree with gcc"
fi
exit "$failed"
