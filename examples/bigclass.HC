// A class of more than sixteen bytes is passed and returned through memory, the
// way the C ABI does it: the caller puts a copy on the stack for an argument, and
// hands a return a pointer to write through. Twenty-four bytes, three words, in
// the middle of the argument list and at the end of it.
class Big
{
  I64 a,b,c;
};

Big Make(I64 x)
{
  Big r;
  r.a=x; r.b=x*2; r.c=x*3;
  return r;
}

I64 Sum(Big q)
{
  return q.a+q.b+q.c;
}

I64 Mix(I64 a,Big q,I64 b)
{
  return a*1000+q.a*100+q.b*10+q.c+b;
}

I64 main()
{
  Big b=Make(3);
  I64 s=Sum(b);
  I64 m=Mix(1,b,2);
  return s+m;
}
