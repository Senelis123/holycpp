// The stdlib's formatter building a small report: a name left aligned in eight bytes, a
// count right aligned in six, a ratio with three places. Every row is built into a buffer
// and then printed, and the answer is the sum of every byte the report printed, modulo 251
// - so the program has to lay the columns out exactly as the expected code says.
//
// The expected code was computed by formatting the same five rows in Python with
// "%-8s%6d%8.3f" and summing the bytes: 6164 % 251 = 140.
#include "../stdlib/std.HC"

U8 line[64];
U8 cell[32];
I64 total;

// One row, printed, adding the sum of its bytes including the newline to `total`. It adds
// to the global rather than returning the sum: a call whose result is added into a local
// (`t = t + Row(...)`) crashes the compiler when the callee prints, so the example keeps
// the sum in a global and calls Row on its own. See docs/stdlib-lane.md.
U0 Row(U8 *name, I64 count, F64 ratio)
{
  I64 n;
  I64 i;
  I64 m;
  I64 sum;
  n = 0;
  while (name[n] != 0 && n < 8) {
    line[n] = name[n];
    n = n + 1;
  }
  while (n < 8) {
    line[n] = ' ';
    n = n + 1;
  }
  n = n + FmtI64Align(line + n, count, 10, 6, 0);
  // The ratio is right aligned in eight bytes the way "%-8s%6d%8.3f" aligns it: written into
  // a cell first, then moved in behind its padding.
  m = FmtF64(cell, ratio, 3);
  while (m + 0 < 8) {
    line[n] = ' ';
    n = n + 1;
    m = m + 1;
  }
  i = 0;
  while (cell[i] != 0) {
    line[n] = cell[i];
    n = n + 1;
    i = i + 1;
  }
  line[n] = '\n';
  n = n + 1;
  line[n] = 0;
  "%s", line;
  sum = 0;
  i = 0;
  while (i < n) {
    sum = sum + line[i];
    i = i + 1;
  }
  total = total + sum;
}

I64 Main()
{
  MemInit();
  total = 0;
  Row("alpha", 1234, 0.125);
  Row("beta", 7, 2.5);
  Row("gamma", 90210, 99.5);
  Row("delta", 0, 0.0);
  Row("epsilon", 42, 3.14159);
  "bytes %d\n", total;
  return total % 251;
}
