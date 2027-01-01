// The same program twice: this file is the HolyC twin of indirect_c.c, and both
// are linked against lib.c, which gcc compiled. The two runs must print the same
// lines. Every call here goes through a function pointer, because the parameter
// list the pointer's declarator writes is what decides the register file and the
// conversion - `dp(7,1.25)` printed 1.250000 for a while, where C prints 8.250000.
F64 dadd(F64 a, F64 b)
{
  return a + b;
}
F64 dsum(F64 a, F64 b, F64 c)
{
  return a + b + c;
}
F64 dhalf(F32 x)
{
  return x / 2.0;
}
I64 dplus(F64 x)
{
  return x + 1;
}
I64 msum(I64 a, I64 b, I64 c, I64 d, I64 e, I64 f, I64 g, I64 h)
{
  return a + b*2 + c*3 + d*4 + e*5 + f*6 + g*7 + h*8;
}
I64 main()
{
  F64 (*dp)(F64,F64) = dadd;
  printf("%f\n", dp(7,1.25));
  F64 (*dq)(F64,F64,F64) = dsum;
  printf("%f\n", dq(1,2,3));
  F64 (*dh)(F32) = dhalf;
  printf("%f\n", dh(5.0));
  I64 (*di)(F64) = dplus;
  printf("%ld\n", di(2.75));
  I64 (*dm)(I64,I64,I64,I64,I64,I64,I64,I64) = msum;
  printf("%ld\n", dm(1,2,3,4,5,6,7,8));
  return 0;
}
