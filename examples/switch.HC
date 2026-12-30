I64 Classify(I64 n)
{
  switch (n) {
    case 1: return 10;
    case 2: return 20;
    case 3: return 30;
    default: return 99;
  }
}

I64 Main()
{
  I64 i, total;
  total=0;
  for (i=1;i<4;i++)
    total=total+Classify(i);
  return total+Classify(7);
}
