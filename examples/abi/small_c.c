// The C twin of small.HC. Same calls, same printed lines.
#include <stdio.h>
#include <stdarg.h>
typedef long I64; typedef unsigned char U8; typedef int I32;
typedef struct { I32 t; I32 d; } D8;
typedef struct { U8 a, b, c; } B3;
I64 d8sum(D8 v)
{
  return v.t + v.d;
}
D8 d8mk(I64 t, I64 d)
{
  D8 v;
  v.t = t;
  v.d = d;
  return v;
}
I64 b3sum(B3 v)
{
  return v.a + v.b + v.c;
}
B3 b3mk(I64 a)
{
  B3 v;
  v.a = a;
  v.b = a + 1;
  v.c = a + 2;
  return v;
}
I64 varg8(I64 n, I64 cnt, ...)
{
  va_list ap;
  va_start(ap, cnt);
  D8 v = va_arg(ap, D8);
  va_end(ap);
  return cnt*1000 + (v.t & 65535) + n;
}
int main()
{
  D8 v;
  v.t = 7;
  v.d = 35;
  printf("%ld\n", d8sum(v));
  printf("%ld\n", d8sum(d8mk(11, 22)));
  B3 b;
  b.a = 1;
  b.b = 2;
  b.c = 3;
  printf("%ld\n", b3sum(b));
  printf("%ld\n", b3sum(b3mk(4)));
  printf("%ld\n", varg8(1, 1, v));
  printf("%ld\n", varg8(2, 1, d8mk(9, 0)));
  printf("%ld\n", (I64)(sizeof(D8)*10 + sizeof(B3)));
  return 0;
}
