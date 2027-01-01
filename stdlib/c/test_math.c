/* The C twin of tests/test_math.HC: the same integer helpers, written the obvious way,
   with a loop where the HolyC++ uses Newton's step. */
#include <stdio.h>
#include <stdlib.h>

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static long m_abs(long v) { return v < 0 ? -v : v; }
static long m_sign(long v) { return v < 0 ? -1 : (v > 0 ? 1 : 0); }
static long m_min(long a, long b) { return a < b ? a : b; }
static long m_max(long a, long b) { return a > b ? a : b; }
static long m_clamp(long v, long lo, long hi) { return v < lo ? lo : (v > hi ? hi : v); }

static long m_gcd(long a, long b)
{
  a = m_abs(a); b = m_abs(b);
  while (b) { long t = a % b; a = b; b = t; }
  return a;
}

static long m_pow(long base, long exp)
{
  long result;
  if (exp < 0) return 0;
  result = 1;
  while (exp) {
    if (exp % 2) result *= base;
    base *= base;
    exp /= 2;
  }
  return result;
}

static long m_isqrt(long v)
{
  long n;
  if (v < 1) return 0;
  for (n = 0; n * n <= v; n++) ;
  return n - 1;
}

static long m_sum(const long *a, long n)
{
  long i, s = 0;
  for (i = 0; i < n; i++) s += a[i];
  return s;
}

int main(void)
{
  long vals[9], i, sum;

  vals[0] = -17; vals[1] = -1; vals[2] = 0; vals[3] = 1; vals[4] = 2;
  vals[5] = 12; vals[6] = 97; vals[7] = 100; vals[8] = 1000000;
  sum = 0;
  for (i = 0; i < 9; i++) {
    printf("abs %ld %ld\n", vals[i], m_abs(vals[i]));
    printf("sign %ld %ld\n", vals[i], m_sign(vals[i]));
    sum += m_abs(vals[i]);
  }
  printf("sum %ld\n", sum);
  printf("min %ld\n", m_min(7, -3));
  printf("max %ld\n", m_max(7, -3));
  printf("clamp_lo %ld\n", m_clamp(-9, 0, 10));
  printf("clamp_hi %ld\n", m_clamp(99, 0, 10));
  printf("clamp_in %ld\n", m_clamp(4, 0, 10));
  printf("gcd_1 %ld\n", m_gcd(48, 18));
  printf("gcd_2 %ld\n", m_gcd(-48, 18));
  printf("gcd_3 %ld\n", m_gcd(0, 9));
  printf("gcd_4 %ld\n", m_gcd(17, 5));
  printf("pow_1 %ld\n", m_pow(2, 10));
  printf("pow_2 %ld\n", m_pow(3, 0));
  printf("pow_3 %ld\n", m_pow(7, 3));
  printf("pow_4 %ld\n", m_pow(5, -2));
  printf("isqrt_1 %ld\n", m_isqrt(0));
  printf("isqrt_2 %ld\n", m_isqrt(1));
  printf("isqrt_3 %ld\n", m_isqrt(99));
  printf("isqrt_4 %ld\n", m_isqrt(100));
  printf("isqrt_5 %ld\n", m_isqrt(1000000));
  printf("isqrt_6 %ld\n", m_isqrt(-4));
  printf("arr_sum %ld\n", m_sum(vals, 9));
  check(m_gcd(48, 18) == 6, 1);
  check(m_isqrt(99) == 9, 2);
  return fails ? 1 : 42;
}
