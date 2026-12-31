#!/bin/sh
# Does the assembly the backend emits actually assemble?
#
# "Compiled to assembly" is a claim about the compiler's own output, and text the
# assembler refuses is not compiled code. This writes every file's assembler out and
# hands it to gcc, so the number has a second witness.
#
#   examples/assemble.sh /path/to/templeos
#
# Needs gcc. Nothing is linked: this asks only whether the text is a program the
# assembler accepts.
set -e
mirror=${1:?usage: assemble.sh <mirror>}
here=$(cd "$(dirname "$0")/.." && pwd)
compiler="$here/compiler/target/release/holycpp"
if [ ! -x "$compiler" ]; then
    echo "build the compiler first: cargo build --release --manifest-path $here/compiler/Cargo.toml" >&2
    exit 1
fi
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
HOLYC_ASM_DIR="$out" "$compiler" files "$mirror" | head -1
ok=0
failed=0
for f in "$out"/*.s; do
    [ -e "$f" ] || continue
    if gcc -c -o /dev/null "$f" 2>"$out/err"; then
        ok=$((ok + 1))
    else
        failed=$((failed + 1))
        echo "== $(basename "$f")"
        sed -n '1,3p' "$out/err"
    fi
done
echo "$ok assembled, $failed refused by the assembler"
[ "$failed" -eq 0 ]
