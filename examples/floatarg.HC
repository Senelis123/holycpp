// A float parameter and a float return value, in the registers the C ABI puts them
// in. Comparing the answer is enough here; converting a float to an integer needs
// ToI64, which the backend does not have yet.
F64 Half(F64 x)
{
  return x/2.0;
}

I64 Main()
{
  F64 y;
  y=Half(84.0);
  if (y==42.0)
    return 42;
  return 1;
}
