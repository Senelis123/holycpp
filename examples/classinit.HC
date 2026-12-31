// A class of nine to sixteen bytes comes back from a call in rax:rdx. A local that
// started from that call stored only rax, so the second half stayed zero: `t.v[1]`
// read 0 where 2 was right, and nothing in the output said so.
class S
{
  I64 v[2];
};

S Make(I64 a)
{
  S s;
  s.v[0]=a;
  s.v[1]=2;
  return s;
}

I64 main()
{
  S t=Make(40);
  return t.v[0]+t.v[1];
}
