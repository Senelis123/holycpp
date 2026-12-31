// `I64 Sum(I64 a[3])` and `U8 Fill(U8 s[])` are C's way of writing a pointer, and the
// parser stopped at the bracket, so a C-style prototype could not be written at all.
// The dimensions are read and dropped; the parameter is a pointer to the element. A
// parameter of more than one dimension is refused by name instead: that is a pointer to
// an array, and a plain pointer would index with the wrong stride and read the wrong
// element without a word of warning.
I64 Sum(I64 a[3])
{
  return a[0]+a[1]+a[2];
}

I64 Len(U8 s[])
{
  I64 n=0;
  while (s[n])
    n++;
  return n;
}

I64 main()
{
  I64 t[3];
  t[0]=40;
  t[1]=1;
  t[2]=1;
  U8 *p="123456789012345678901234567890123456789012";
  if (Len(p)!=42)
    return 0;
  return Sum(t);
}
