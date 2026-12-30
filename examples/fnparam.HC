// A function-pointer parameter keeps its name, so a call through it is an
// indirect call on the argument, not an unknown name. Exits with 49.
I64 Add(I64 x,I64 y)
{
  return x+y;
}

I64 Apply(I64 (*op)(I64 a,I64 b),I64 a,I64 b)
{
  return op(a,b);
}

I64 Main()
{
  return Apply(Add,20,29);
}
