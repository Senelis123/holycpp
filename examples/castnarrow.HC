// A cast to a narrow integer truncates wherever it stands, not only when its
// result is stored into a narrow variable. Before this, `(U8)540` was still 540
// in an argument, in a sum and in a comparison, and a differential run against
// gcc turned a `>` the other way because of it.
I64 take(I64 v)
{
  return v;
}

I64 main()
{
  U16 a=540;
  U32 c=0x12345;
  U64 e=0x1234567890;
  I64 neg=-200;
  I64 r=0;
  if ((U8)a == 28) r=r+1;
  if (take((U8)a) == 28) r=r+2;
  if ((279 + (U8)a) == 307) r=r+4;
  if ((U16)c == 0x2345) r=r+8;
  if ((I8)neg == 56) r=r+16;
  if ((U32)e == 0x34567890) r=r+32;
  return r;
}
