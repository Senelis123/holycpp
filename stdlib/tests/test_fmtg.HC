// FmtF64G against printf's "%.*g": the fewest digits asked for, trailing zeros dropped, and the
// exponent form once the decimal exponent is below -4 or at least the precision. The C twin
// prints the same lines with printf, and fmt_sweep.py --general widens the check.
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
  FmtF64G(buf, 3.14159, 6);
  Check("g 3.14159 p6", "3.14159");
  FmtF64G(buf, 0.0001234, 3);
  Check("g 0.0001234 p3", "0.000123");
  // A decimal exponent at the precision switches to the exponent form.
  FmtF64G(buf, 1234567.0, 6);
  Check("g 1234567 p6", "1.23457e+06");
  FmtF64G(buf, 1234.5, 3);
  Check("g 1234.5 p3", "1.23e+03");
  // Trailing zeros are dropped, and the point with them.
  FmtF64G(buf, 100.0, 6);
  Check("g 100 p6", "100");
  FmtF64G(buf, 0.0, 6);
  Check("g 0.0 p6", "0");
  FmtF64G(buf, -0.0, 6);
  Check("g -0.0 p6", "-0");
  FmtF64G(buf, 0.0001, 2);
  Check("g 0.0001 p2", "0.0001");
  FmtF64G(buf, 1e-300, 4);
  Check("g 1e-300 p4", "1e-300");
  FmtF64G(buf, 123456789.0, 3);
  Check("g 123456789 p3", "1.23e+08");
  FmtF64G(buf, 1.7976931348623157e308, 17);
  Check("g dblmax p17", "1.7976931348623157e+308");
  if (fails)
    return 1;
  return 42;
}
