I64 Twice(I64 x)
{
  return x*2;
}

I64 Main()
{
  return Twice(Twice(10)+1);
}
