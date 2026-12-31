// A class by value in the middle of the argument list: the words of `p` take two
// registers and the argument after it has to shift up by one.
class Pair
{
  I64 a;
  I64 b;
};

I64 Mix(I64 x, Pair p, I64 y)
{
  return x+p.a+p.b+y;
}

I64 Main()
{
  Pair q;
  q.a=10;
  q.b=20;
  return Mix(6,q,6);
}
