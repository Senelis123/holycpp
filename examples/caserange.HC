// `case 1...9:` is one arm for a whole range. Exits with 42 when all four
// checks hold: 5 and 9 inside, 0 and 10 outside.
I64 Bucket(I64 v)
{
  I64 r;
  switch (v)
  {
  case 1...9:
    r=7;
    break;
  default:
    r=1;
    break;
  }
  return r;
}

I64 Main()
{
  if (Bucket(5)!=7) return 1;
  if (Bucket(9)!=7) return 2;
  if (Bucket(0)!=1) return 3;
  if (Bucket(10)!=1) return 4;
  return 42;
}
