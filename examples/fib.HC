I64 Fib(I64 n)
{
  if (n<2) return n;
  return Fib(n-1)+Fib(n-2);
}

I64 Main()
{
  I64 i, total;
  total=0;
  for (i=0;i<10;i++)
    total=total+Fib(i);
  return total;
}
