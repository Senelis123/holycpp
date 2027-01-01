// An unnamed union or class that carries a declarator names one member of that
// type: `union { I64 w; U8 b[8]; } u;` is a member `u` with a layout of its own,
// not a set of fields the outer class takes over. The fields overlap, so writing
// the low byte of the union reads back through the other name.
class D
{
  I64 a;
  union
  {
    I64 w;
    U8 b[8];
  } u;
};
I64 main()
{
  D d;
  d.a=40;
  d.u.w=2;
  if(d.a+d.u.w!=42) return 1;
  d.u.b[0]=7;
  if(d.u.w!=7) return 2;
  d.u.w=2;
  if(d.u.b[0]!=2) return 3;
  return 42;
}
