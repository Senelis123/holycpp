// The usual arithmetic conversions: an operand of a narrower type converts to
// the wider one, and a type narrower than an int is promoted to a signed int
// first. `U32 u; I64 b; u-b` is an I64 subtraction in C, not a 32-bit one that
// wraps: before this it answered 4294967196 where -100 was right.
I64 main()
{
  U32 u=100;
  I64 b=200;
  U32 big=4000000000;
  U8 n=100;
  U16 m=200;
  I64 r=0;
  if (u - b == -100) r=r+1;
  if ((U32)u - (I64)b == -100) r=r+2;
  if (b - big == -3999999800) r=r+4;
  if (n - m == -100) r=r+8;
  if (big + b == 4000000200) r=r+16;
  if ((I64)u * b == 20000) r=r+32;
  return r;
}
