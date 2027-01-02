// The HolyC twin of big_c.c: a class of more than sixteen bytes, which the calling
// convention passes through memory rather than in registers. Every call here goes
// through the shared C library compiled by gcc, so a value handed over the wrong
// way shows up as a different printed line.
class Big { I64 a; I64 b; I64 c; };
// The C library's side, declared the way the other pairs declare theirs.
Big mkbig(I64 a, I64 b, I64 c);
I64 sumbig(Big x);
I64 bigmid(I64 p, Big x, I64 q);
Big bigadd(Big x, I64 d);
F64 bigf(Big x, F64 f);
I64 main()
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
  printf("%ld\n", sizeof(Big));
  return 0;
}
