// bigint.HC against numbers worked out independently: factorials, powers of two and the
// carries at a limb boundary. Every case prints what the library wrote and checks it against
// the answer, so a wrong digit shows which case it was. bignum_check.py is the wider check,
// against Python's integers over random values.
#include "../std.HC"

I64 fails;
U8 buf[200];

U0 Check(U8 *label, U8 *want)
{
  "%s %s\n", label, buf;
  if (StrCmp(buf, want) != 0) {
    fails = fails + 1;
    "FAIL %s: wanted %s\n", label, want;
  }
}

// a = a * k for every k from 2 to top.
U0 Factorial(Big *a, I64 top)
{
  Big k;
  I64 i;
  BigSetI64(a, 1);
  i = 2;
  while (i <= top) {
    BigSetI64(&k, i);
    BigMul(a, a, &k);
    i = i + 1;
  }
}

I64 Main()
{
  Big a, b, r, q;
  I64 c;
  MemInit();
  BigInit(&a);
  BigToStr(buf, &a);
  Check("zero", "0");

  BigSetI64(&a, 0 - 9223372036854775807);
  BigToStr(buf, &a);
  Check("i64 min+1", "-9223372036854775807");

  BigFromStr(&a, "18446744073709551616");
  BigToStr(buf, &a);
  Check("2^64", "18446744073709551616");

  BigFromStr(&a, "170141183460469231731687303715884105729");
  BigToStr(buf, &a);
  Check("2^127+1", "170141183460469231731687303715884105729");

  // 2^64-1 squared: the carry runs through every limb above it.
  BigFromStr(&a, "18446744073709551615");
  BigMul(&r, &a, &a);
  BigToStr(buf, &r);
  Check("(2^64-1)^2", "340282366920938463426481119284349108225");

  Factorial(&a, 20);
  BigToStr(buf, &a);
  Check("20!", "2432902008176640000");

  Factorial(&a, 80);
  BigToStr(buf, &a);
  Check("80!", "71569457046263802294811533723186532165584657342365752577109445058227039255480148842668944867280814080000000000000000000");

  // Subtraction both ways, and a negative product.
  BigFromStr(&a, "1000000000000000000000000000000");
  BigFromStr(&b, "1");
  BigSub(&r, &a, &b);
  BigToStr(buf, &r);
  Check("10^30-1", "999999999999999999999999999999");
  BigSub(&r, &b, &a);
  BigToStr(buf, &r);
  Check("1-10^30", "-999999999999999999999999999999");
  BigSetI64(&a, 0 - 123456789);
  BigSetI64(&b, 987654321);
  BigMul(&r, &a, &b);
  BigToStr(buf, &r);
  Check("neg product", "-121932631112635269");

  // Division, which truncates towards zero the way C does and keeps the sign on the remainder.
  BigFromStr(&a, "1000000000000000000000000000000");
  BigSetI64(&b, 7);
  BigDivMod(&r, &q, &a, &b);
  BigToStr(buf, &r);
  Check("10^30/7", "142857142857142857142857142857");
  BigToStr(buf, &q);
  Check("10^30%7", "1");
  BigFromStr(&a, "18446744073709551615");
  BigSetI64(&b, 4294967297);
  BigDivMod(&r, &q, &a, &b);
  BigToStr(buf, &r);
  Check("(2^64-1)/(2^32+1)", "4294967295");
  BigToStr(buf, &q);
  Check("(2^64-1)%(2^32+1)", "0");
  BigSetI64(&a, 0 - 100);
  BigSetI64(&b, 7);
  BigDivMod(&r, &q, &a, &b);
  BigToStr(buf, &r);
  Check("-100/7", "-14");
  BigToStr(buf, &q);
  Check("-100%7", "-2");
  // Dividing by zero answers zero rather than faulting; the caller can see the divisor is zero.
  BigSetI64(&a, 42);
  BigInit(&b);
  BigDivMod(&r, &q, &a, &b);
  BigToStr(buf, &r);
  Check("42/0", "0");

  // Comparison, both signs and equal magnitudes.
  BigFromStr(&a, "1000000000000000000000");
  BigFromStr(&b, "999999999999999999999");
  c = BigCmp(&a, &b);
  "cmp bigger %d\n", c;
  if (c != 1) {
    fails = fails + 1;
    "FAIL cmp: wanted 1, got %d\n", c;
  }
  BigSetI64(&b, 0 - 5);
  c = BigCmp(&a, &b);
  if (c != 1) {
    fails = fails + 1;
    "FAIL cmp sign: wanted 1, got %d\n", c;
  }
  BigSetI64(&a, 0 - 5);
  c = BigCmp(&a, &b);
  "cmp equal %d\n", c;
  if (c != 0) {
    fails = fails + 1;
    "FAIL cmp equal: wanted 0, got %d\n", c;
  }
  if (fails)
    return 1;
  return 42;
}
