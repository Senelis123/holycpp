// fmt.HC against the numbers themselves: every case prints the label and the bytes the
// formatter wrote, and checks them against the answer worked out by hand, so the print is
// there for c/test_fmt.c to compare against printf's own formatting of the same value.
#include "../std.HC"

I64 fails;
U8 buf[64];

U0 Check(U8 *label, U8 *want)
{
  "%s [%s]\n", label, buf;
  if (StrCmp(buf, want) != 0) {
    fails = fails + 1;
    "FAIL %s: wanted [%s]\n", label, want;
  }
}

I64 Main()
{
  MemInit();
  FmtI64(buf, 0, 10);
  Check("i64 0 b10", "0");
  FmtI64(buf, 42, 10);
  Check("i64 42 b10", "42");
  FmtI64(buf, -42, 10);
  Check("i64 -42 b10", "-42");
  FmtI64(buf, 9223372036854775807, 10);
  Check("i64 max b10", "9223372036854775807");
  FmtI64(buf, -9223372036854775807, 10);
  Check("i64 -max b10", "-9223372036854775807");
  FmtI64(buf, 255, 16);
  Check("i64 255 b16", "ff");
  FmtI64(buf, 255, 8);
  Check("i64 255 b8", "377");
  FmtI64(buf, 255, 2);
  Check("i64 255 b2", "11111111");
  FmtI64(buf, 1234567890, 36);
  Check("i64 1234567890 b36", "kf12oi");
  FmtU64(buf, 0 - (U64)1, 10);
  Check("u64 max b10", "18446744073709551615");
  FmtU64(buf, 0 - (U64)1, 16);
  Check("u64 max b16", "ffffffffffffffff");
  FmtU64(buf, 0, 16);
  Check("u64 0 b16", "0");
  FmtI64Pad(buf, 42, 10, 5);
  Check("pad 42 w5 b10", "00042");
  FmtI64Pad(buf, -42, 10, 5);
  Check("pad -42 w5 b10", "-0042");
  FmtI64Pad(buf, 42, 10, 2);
  Check("pad 42 w2 b10", "42");
  FmtI64Align(buf, 42, 10, 5, 0);
  Check("align 42 w5 right", "   42");
  FmtI64Align(buf, 42, 10, 5, 1);
  Check("align 42 w5 left", "42   ");
  FmtI64Align(buf, 12345, 10, 5, 0);
  Check("align 12345 w5 right", "12345");
  FmtI64Align(buf, -7, 10, 4, 0);
  Check("align -7 w4 right", "  -7");
  if (fails)
    return 1;
  return 42;
}
