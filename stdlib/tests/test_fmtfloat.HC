// fmt.HC's float writer against printf's own answers: every case prints the label and the
// bytes written, checks them against the answer worked out by hand, and c/test_fmtfloat.c
// prints the same lines with "%.*f" so a disagreement shows as a diff.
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
  FmtF64(buf, 3.14159, 2);
  Check("f64 3.14159 p2", "3.14");
  FmtF64(buf, -3.14159, 2);
  Check("f64 -3.14159 p2", "-3.14");
  // Half way rounds to the even digit, the way printf does it.
  FmtF64(buf, 2.5, 0);
  Check("f64 2.5 p0", "2");
  FmtF64(buf, 3.5, 0);
  Check("f64 3.5 p0", "4");
  FmtF64(buf, 0.5, 0);
  Check("f64 0.5 p0", "0");
  FmtF64(buf, -2.5, 0);
  Check("f64 -2.5 p0", "-2");
  FmtF64(buf, -3.5, 0);
  Check("f64 -3.5 p0", "-4");
  // 2.675 is a double just under the half, so both sides answer 2.67.
  FmtF64(buf, 2.675, 2);
  Check("f64 2.675 p2", "2.67");
  FmtF64(buf, 9.999, 2);
  Check("f64 9.999 p2", "10.00");
  FmtF64(buf, 0.0, 3);
  Check("f64 0.0 p3", "0.000");
  FmtF64(buf, 1.0, 0);
  Check("f64 1.0 p0", "1");
  FmtF64(buf, 1234.5678, 3);
  Check("f64 1234.5678 p3", "1234.568");
  FmtF64(buf, -0.004, 2);
  Check("f64 -0.004 p2", "-0.00");
  FmtF64(buf, 100.0, 1);
  Check("f64 100.0 p1", "100.0");
  FmtF64(buf, 1e15, 2);
  Check("f64 1e15 p2", "1000000000000000.00");
  if (fails)
    return 1;
  return 42;
}
