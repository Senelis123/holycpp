// An index into an array of classes steps one class, not one word. Reading the
// built-in word size instead made `g[1]` land inside `g[0]`, and every store
// through it overwrote a neighbour: three fields of a twenty-four byte class.
class Big
{
  I64 a,b,c;
};

Big g[3];

I64 Sum(Big q)
{
  return q.a+q.b+q.c;
}

I64 main()
{
  g[0].a=1; g[0].b=2; g[0].c=3;
  g[1].a=10; g[1].b=20; g[1].c=30;
  g[2].a=100; g[2].b=200; g[2].c=300;
  return (Sum(g[0])+Sum(g[1])+Sum(g[2])) % 251;
}
