class Pair
{
  I64 a;
  I64 b;
};

I64 Add(Pair p)
{
  return p.a+p.b;
}

I64 Main()
{
  I64 (*f)(Pair);
  Pair q;
  q.a=20;
  q.b=22;
  f=&Add;
  return f(q);
}
