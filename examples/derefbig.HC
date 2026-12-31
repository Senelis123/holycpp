// A class of twenty-four bytes copied through a pointer: `*p=c` and `Big d=*p`.
// Both are the whole class, not its first word.
class Big
{
  I64 a,b,c;
};

I64 Sum(Big q)
{
  return q.a*100+q.b*10+q.c;
}

I64 main()
{
  Big b;
  b.a=1; b.b=2; b.c=3;
  Big *p=&b;
  Big c;
  c.a=4; c.b=5; c.c=6;
  *p=c;
  Big d=*p;
  return Sum(d);
}
