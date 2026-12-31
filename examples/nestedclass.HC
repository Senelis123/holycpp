class Inner
{
  I64 a;
  I64 b;
};

class Outer
{
  I64 tag;
  Inner in;
  I64 tail;
};

I64 Main()
{
  Outer o;
  o.tag=1;
  o.in.a=2;
  o.in.b=3;
  o.tail=4;
  return o.tag+o.in.a+o.in.b+o.tail;
}
