I64 main()
{
  I64 r=0;
  if (-7/2 == -3) r=r+1;
  if (-7%2 == -1) r=r+1;
  if (7/-2 == -3) r=r+1;
  if (-8>>1 == -4) r=r+1;
  if ((I64)-2.7 == -2) r=r+1;
  U8 a=200;
  U8 b=100;
  if (a+b == 300) r=r+1;
  I64 x=-16;
  if (x/4 == -4) r=r+1;
  if (x%4 == 0) r=r+1;
  U64 u=0xFFFFFFFFFFFFFFFF;
  if (u/2 == 0x7FFFFFFFFFFFFFFF) r=r+1;
  return r*10+2;
}
