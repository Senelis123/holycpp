// A class passed by value is not one value: the C ABI gives it two registers when it
// is nine to sixteen bytes. Handing over the first word and reading the second half
// out of the saved frame pointer returned 180 for 42.
class Pair
{
  I64 a;
  I64 b;
};

I64 Sum(Pair p)
{
  return p.a+p.b;
}

I64 Main()
{
  Pair q;
  q.a=20;
  q.b=22;
  return Sum(q);
}
