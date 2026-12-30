F64 Half(F64 x)
{
  return x/2.0;
}

I64 Main()
{
  F64 v;
  v=Half(15.0);
  if (v>7.0)
    v=v+0.5;
  return (I64)(v*10.0);
}
