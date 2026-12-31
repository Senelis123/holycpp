// A parameter of more than one dimension decays to a pointer whose pointee is a
// row: `m[i][j]` steps a row for `i` and an element for `j`, for numbers and for
// classes alike.
class P { I64 x,y; };
I64 sum(I64 m[2][3])
{
  I64 i,j,n=0;
  for(i=0;i<2;i++)
    for(j=0;j<3;j++)
      n=n+m[i][j];
  return n;
}
I64 pick(P m[2][3])
{
  return m[1][2].x+m[0][1].y;
}
I64 main()
{
  I64 m[2][3];
  P p[2][3];
  I64 i,j;
  for(i=0;i<2;i++)
    for(j=0;j<3;j++)
      m[i][j]=i*3+j;
  p[1][2].x=40;
  p[0][1].y=2;
  return sum(m)+pick(p)-15;
}
