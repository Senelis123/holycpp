// FmtF64Shortest against the shortest round-trip forms themselves: the fewest digits that read
// back as the same double. There is no printf spelling of that, so the oracle is Python's
// repr(), which is the shortest round-trip form there is a plain check for - fmt_sweep.py
// --shortest runs a few hundred values through it. Each answer here was read off repr.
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
  FmtF64Shortest(buf, 0.1);
  Check("0.1", "0.1");
  FmtF64Shortest(buf, 1.0 / 3.0);
  Check("1/3", "0.3333333333333333");
  FmtF64Shortest(buf, 2.0 / 3.0);
  Check("2/3", "0.6666666666666666");
  FmtF64Shortest(buf, 3.14159);
  Check("3.14159", "3.14159");
  FmtF64Shortest(buf, 1.5);
  Check("1.5", "1.5");
  // %g's rule, with the switch at 16 the way repr switches: 100 stays fixed, 1e16 does not.
  FmtF64Shortest(buf, 100.0);
  Check("100.0", "100");
  FmtF64Shortest(buf, 1e16);
  Check("1e16", "1e+16");
  FmtF64Shortest(buf, 0.0001);
  Check("0.0001", "0.0001");
  FmtF64Shortest(buf, 1e-5);
  Check("1e-5", "1e-05");
  FmtF64Shortest(buf, 1e300);
  Check("1e300", "1e+300");
  FmtF64Shortest(buf, 5e-324);
  Check("5e-324", "5e-324");
  FmtF64Shortest(buf, 123456789012345680.0);
  Check("big", "1.2345678901234568e+17");
  FmtF64Shortest(buf, -2.5e-8);
  Check("-2.5e-8", "-2.5e-08");
  if (fails)
    return 1;
  return 42;
}
