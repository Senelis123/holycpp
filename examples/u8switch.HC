I64 Pick(U8 n)
{
  switch (n) {
    case 1: return 10;
    case 200: return 20;
    default: return 30;
  }
}

I64 Main()
{
  return Pick(1)+Pick(200);
}
