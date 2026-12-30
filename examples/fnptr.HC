// A function's name in a value position is its address, and a call through a
// variable is an indirect call. Exits with 42.
I64 Twice(I64 x)
{
  return x+x;
}

I64 Main()
{
  I64 (*fp)(I64 x);
  fp=Twice;
  return fp(21);
}
