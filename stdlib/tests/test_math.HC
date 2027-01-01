// The integer helpers, over a table of values including the awkward ones: zero, one,
// negatives, and numbers whose square root is exact.
#include "../std.HC"

I64 fails;

U0 Check(I64 ok, I64 id)
{
  if (!ok) {
    fails = fails + 1;
    "FAIL %d\n", id;
  }
}

I64 Main()
{
  I64 vals[9];
  I64 i, sum;
  vals[0] = -17;
  vals[1] = -1;
  vals[2] = 0;
  vals[3] = 1;
  vals[4] = 2;
  vals[5] = 12;
  vals[6] = 97;
  vals[7] = 100;
  vals[8] = 1000000;
  sum = 0;
  for (i = 0; i < 9; i++) {
    "abs %d %d\n", vals[i], MathAbs(vals[i]);
    "sign %d %d\n", vals[i], MathSign(vals[i]);
    sum = sum + MathAbs(vals[i]);
  }
  "sum %d\n", sum;
  "min %d\n", MathMin(7, -3);
  "max %d\n", MathMax(7, -3);
  "clamp_lo %d\n", MathClamp(-9, 0, 10);
  "clamp_hi %d\n", MathClamp(99, 0, 10);
  "clamp_in %d\n", MathClamp(4, 0, 10);
  "gcd_1 %d\n", MathGcd(48, 18);
  "gcd_2 %d\n", MathGcd(-48, 18);
  "gcd_3 %d\n", MathGcd(0, 9);
  "gcd_4 %d\n", MathGcd(17, 5);
  "pow_1 %d\n", MathPow(2, 10);
  "pow_2 %d\n", MathPow(3, 0);
  "pow_3 %d\n", MathPow(7, 3);
  "pow_4 %d\n", MathPow(5, -2);
  "isqrt_1 %d\n", MathIsqrt(0);
  "isqrt_2 %d\n", MathIsqrt(1);
  "isqrt_3 %d\n", MathIsqrt(99);
  "isqrt_4 %d\n", MathIsqrt(100);
  "isqrt_5 %d\n", MathIsqrt(1000000);
  "isqrt_6 %d\n", MathIsqrt(-4);
  "arr_sum %d\n", MathSum(vals, 9);
  Check(MathGcd(48, 18) == 6, 1);
  Check(MathIsqrt(99) == 9, 2);
  if (fails)
    return 1;
  return 42;
}
