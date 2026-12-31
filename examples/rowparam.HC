// A parameter that is a pointer to a row: `I64 (*m)[3]` says what it points at,
// so `m[i][j]` steps a row for `i` and an element for `j`. The brackets after the
// parens used to stop the parser at the `[`.
I64 pick(I64 (*m)[3])
{
  return m[1][0]+m[0][1];
}
I64 main()
{
  I64 a[2][3];
  a[0][1]=2;
  a[1][0]=40;
  return pick(a);
}
