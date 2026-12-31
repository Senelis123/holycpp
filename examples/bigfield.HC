// A field of a class that a call returned, and a class field copied from another
// class field. `Make(2).a` has no variable to take the address of: the value lives in
// the temporary the caller handed the callee, and the field is read from there.
class Big
{
  I64 a,b,c;
};

class Box
{
  Big in;
  I64 tag;
};

Big Make(I64 x)
{
  Big r;
  r.a=x; r.b=x+1; r.c=x+2;
  return r;
}

I64 main()
{
  Box x,y;
  x.in=Make(3);
  x.tag=7;
  y.in=x.in;
  y.tag=1;
  return y.in.a*100+y.in.b*10+y.in.c+y.tag+Make(2).a+sizeof(Big);
}
