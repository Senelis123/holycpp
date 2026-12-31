// A pointer to a row of a two-dimensional array: `(*p)[n]` in the declarator, then
// `p=&t[1]`, and `(*p)[i]` indexes that row. Reading the brackets as the end of a
// function-pointer declarator left the `[` unconsumed and the file did not parse.
I64 main()
{
  I64 t[2][3];
  I64 (*p)[3];
  t[0][1]=2;
  t[1][0]=40;
  t[1][2]=0;
  p=&t[1];
  return (*p)[0]+(*p)[2]+t[0][1];
}
