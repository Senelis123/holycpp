class Pair
{
  I64 a;
  I64 b;
};

I64 Sum8(I64 a, I64 b, I64 c, I64 d, I64 e, I64 f, Pair p)
{
  return a+b+c+d+e+f+p.a+p.b;
}

I64 Main()
{
  Pair q;
  q.a=10;
  q.b=10;
  return Sum8(1,2,3,4,5,6,q);
}
