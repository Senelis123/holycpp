// An array of classes passed to a pointer parameter. An array decays to its address,
// so the call passes one word; counting the element's two registers instead handed the
// callee the first two fields of `t[0]` as two separate arguments, and every read
// through the parameter walked off into nothing. The same program with gcc exits 42.
class P
{
  I64 x,y;
};

P t[2];

I64 Sum(P *p,I64 n)
{
  I64 s=0;
  for(I64 i=0;i<n;i++)
    s+=p[i].x+p[i].y;
  return s;
}

I64 main()
{
  t[0].x=1; t[0].y=2;
  t[1].x=3; t[1].y=4;
  return Sum(t,2)*4+2;
}
