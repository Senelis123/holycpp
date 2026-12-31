class Pair
{
  I64 a;
  I64 b;
};

Pair Swap(Pair p)
{
  Pair r;
  r.a=p.b;
  r.b=p.a;
  return r;
}

I64 Main()
{
  Pair q, s;
  q.a=1;
  q.b=2;
  s=Swap(q);
  return s.a*10+s.b;
}
