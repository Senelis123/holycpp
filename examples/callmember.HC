// A member read straight off a call that returns a class: `mk().x`. A class of
// sixteen bytes or less comes back in two registers, so the field is read from a
// temporary the caller spills those words into - not from an address the callee
// never made.
class P
{
  I64 x,y;
};
P mk()
{
  P p;
  p.x=40;
  p.y=2;
  return p;
}
P rec(I64 n)
{
  P p;
  if(n<=0)
  {
    p.x=40;
    p.y=2;
    return p;
  }
  p=rec(n-1);
  p.x=p.x+1;
  return p;
}
P (*fp)()=mk;
I64 main()
{
  if(mk().x+mk().y!=42) return 1;
  if(rec(1).x!=41) return 2;
  if(fp().y!=2) return 3;
  if(rec(2).x!=42) return 4;
  return 42;
}
