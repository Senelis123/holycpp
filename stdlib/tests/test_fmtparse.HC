// FmtParseF64, the reader: decimal text to the nearest double, rounded to even on a tie. Each
// case reads a string and writes the value back in its shortest form, so a reader that lands on
// the wrong double shows up as a different string and not as a number that merely looks close.
// The expected strings are Python's repr of float() of the same text, and fmt_sweep.py --parse
// runs a few hundred of them.
#include "../std.HC"

I64 fails;
U8 buf[64];

U0 Check(U8 *text, U8 *want)
{
  FmtF64Shortest(buf, FmtParseF64(text, NULL));
  "%s -> %s\n", text, buf;
  if (StrCmp(buf, want) != 0) {
    fails = fails + 1;
    "FAIL %s: wanted %s\n", text, want;
  }
}

I64 Main()
{
  U8 *rest;
  F64 v;
  MemInit();
  Check("0.1", "0.1");
  Check("1e300", "1e+300");
  Check("3.14159", "3.14159");
  Check("-2.5e-8", "-2.5e-08");
  Check("0.000001", "1e-06");
  Check("0", "0");
  Check("-0", "-0");
  // The ends of the range, and a value with more digits than a double can hold.
  Check("5e-324", "5e-324");
  Check("2.2250738585072014e-308", "2.2250738585072014e-308");
  Check("1.7976931348623157e308", "1.7976931348623157e+308");
  Check("123456789012345678901234567890", "1.2345678901234568e+29");
  // The reader stops at the first byte that is not part of a number.
  v = FmtParseF64("2.5 + 1", &rest);
  "%s\n", "rest";
  if (rest[0] != ' ')
    fails = fails + 1;
  if (v != 2.5)
    fails = fails + 1;
  if (fails)
    return 1;
  return 42;
}
