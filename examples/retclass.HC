class Pair
{
  I64 a;
  I64 b;
};

Pair Make(I64 a, I64 b)
{
  Pair p;
  p.a=a;
  p.b=b;
  return p;
}

I64 Main()
{
  Pair q;
  q=Make(20,22);
  return q.a+q.b;
}
