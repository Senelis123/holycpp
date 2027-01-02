#!/bin/sh
# Check the stdlib against gcc itself, the way examples/abi.sh checks the calling
# convention. Every test has a twin under c/ - the same operations written in plain C,
# with libc where libc does the job (strlen, qsort, malloc) and a deliberately naive
# algorithm where the stdlib is clever (a linear scan where the stdlib hashes).
#
# Both programs print one line per answer and the lines have to match, so a data
# structure that is wrong in a way its own test does not look for still fails here.
#
# Needs gcc and a built compiler:
#   cargo build --release --manifest-path ../compiler/Cargo.toml
#   ./verify.sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
compiler=${COMPILER:-$here/../compiler/target/release/holycpp}
tmp=${TMPDIR:-/tmp}/holycpp-stdlib-verify
mkdir -p "$tmp"
failed=0
count=0
# Tests whose oracle is not a C twin. The parsers are checked against the compiler's own
# parser by parse_check.py over whole files, and the big integers against Python's by
# bignum_check.py; a C twin would be a second implementation rather than a check on this one.
twinless="test_parse test_parse_shapes test_bigint test_fmtshort test_fmtparse test_lexnum"

if [ ! -x "$compiler" ]; then
  echo "no compiler at $compiler - build it first, or set COMPILER"
  exit 1
fi

for src in "$here"/tests/*.HC; do
  name=$(basename "$src" .HC)
  twin="$here/c/$name.c"
  if [ ! -f "$twin" ]; then
    case " $twinless " in
      *" $name "*)
        # The oracle is a script rather than a C twin: the parsers against the compiler's own
        # parser, the big integers against Python's.
        case "$name" in
          test_bigint) oracle="bignum_check.py against Python's integers" ;;
          test_fmtshort) oracle="fmt_sweep.py --shortest against Python's repr" ;;
          test_fmtparse) oracle="fmt_sweep.py --parse against Python's float()" ;;
          test_lexnum) oracle="lex_fuzz.py against the compiler's own lexer" ;;
          *) oracle="parse_check.py against the compiler" ;;
        esac
        echo "ok   $name: no C twin, checked by $oracle"
        continue
        ;;
    esac
    echo "FAIL $name: no C twin at c/$name.c"
    failed=1
    continue
  fi
  if ! "$compiler" build "$src" --include "$here" > "$tmp/$name.s" 2> "$tmp/$name.err"; then
    echo "FAIL $name: the compiler refused it"
    sed -n '1,3p' "$tmp/$name.err"
    failed=1
    continue
  fi
  if ! gcc -no-pie -o "$tmp/$name.holy" "$tmp/$name.s" 2> "$tmp/$name.link"; then
    echo "FAIL $name: the assembler or linker refused the HolyC++ build"
    sed -n '1,3p' "$tmp/$name.link"
    failed=1
    continue
  fi
  if ! gcc -w -o "$tmp/$name.c" "$twin" 2> "$tmp/$name.cerr"; then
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
    sed -n '1,14p' "$tmp/$name.diff"
    failed=1
  fi
done

if [ "$failed" = 0 ]; then
  echo "all $count stdlib tests agree with gcc"
fi
exit "$failed"
