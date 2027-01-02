// The same program twice: this file is the HolyC twin of small_c.c. It covers the
// two class sizes that have no register width to match them - exactly eight bytes,
// which travels in one integer slot, and three bytes, which has to travel packed -
// and it passes the eight-byte class through a `...` list as well, where the value
// is one word and nothing else.
class D8 { I32 t; I32 d; };
class B3 { U8 a, b, c; };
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
I64 varg8(I64 n, ...)
{
  return argc*1000 + (argv[0] & 65535) + n;
}
I64 main()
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
  printf("%ld\n", varg8(1, v));
  printf("%ld\n", varg8(2, d8mk(9, 0)));
  printf("%ld\n", sizeof(D8)*10 + sizeof(B3));
  return 0;
}
