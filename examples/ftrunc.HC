I64 Main()
{
  F64 x;
  x=-3.7;
  if (ToI64(x) != -3)
    return 1;
  x=3.7;
  if (ToI64(x) != 3)
    return 2;
  return 42;
}
