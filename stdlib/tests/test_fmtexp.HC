// FmtF64Exp against printf's own answers: one digit, the point, the places asked for, and the
// exponent. c/test_fmtexp.c prints the same lines with "%.*e", and fmt_sweep.py --exponent
// widens the check to a thousand values.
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
  FmtF64Exp(buf, 3.14159, 2);
  Check("exp 3.14159 p2", "3.14e+00");
  FmtF64Exp(buf, 1234.5678, 3);
  Check("exp 1234.5678 p3", "1.235e+03");
  FmtF64Exp(buf, 0.000123, 2);
  Check("exp 0.000123 p2", "1.23e-04");
  // 9.999 rounds up through the nines and the exponent grows with it.
  FmtF64Exp(buf, 9.999, 2);
  Check("exp 9.999 p2", "1.00e+01");
  FmtF64Exp(buf, 0.0, 3);
  Check("exp 0.0 p3", "0.000e+00");
  FmtF64Exp(buf, -0.0, 2);
  Check("exp -0.0 p2", "-0.00e+00");
  FmtF64Exp(buf, -2.5e-7, 1);
  Check("exp -2.5e-7 p1", "-2.5e-07");
  FmtF64Exp(buf, 1e-30, 2);
  Check("exp 1e-30 p2", "1.00e-30");
  FmtF64Exp(buf, 1e30, 2);
  Check("exp 1e30 p2", "1.00e+30");
  FmtF64Exp(buf, 6.02214076e23, 4);
  Check("exp avogadro p4", "6.0221e+23");
  if (fails)
    return 1;
  return 42;
}
