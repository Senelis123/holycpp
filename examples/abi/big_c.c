// The C twin of big.HC. Same calls, same printed lines.
#include <stdio.h>
typedef long I64;
typedef struct { long a, b, c; } Big;
Big mkbig(long a, long b, long c);
long sumbig(Big x);
long bigmid(long p, Big x, long q);
Big bigadd(Big x, long d);
double bigf(Big x, double f);
int main()
{
  Big v;
  v.a = 1;
  v.b = 2;
  v.c = 3;
  printf("%ld\n", sumbig(v));
  printf("%ld\n", sumbig(mkbig(4, 5, 6)));
  printf("%ld\n", bigmid(10, v, 20));
  printf("%ld\n", bigmid(10, mkbig(7, 8, 9), 20));
  printf("%ld\n", sumbig(bigadd(v, 5)));
  printf("%ld\n", sumbig(bigadd(mkbig(1, 1, 1), 2)));
  printf("%f\n", bigf(v, 0.5));
  printf("%f\n", bigf(mkbig(2, 3, 4), 1.5));
  printf("%ld\n", (I64)sizeof(Big));
  return 0;
}
