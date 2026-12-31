// An array of function pointers. The declarator put the brackets after the name, as in
// `I64 (*t[2])(I64,I64)`, and the parser refused the file: a dispatch table is ordinary
// TempleOS code, not a corner. The same program built with gcc exits 42.
I64 Add(I64 a,I64 b)
{
  return a+b;
}

I64 Sub(I64 a,I64 b)
{
  return a-b;
}

I64 main()
{
  I64 (*t[2])(I64,I64);
  t[0]=Add;
  t[1]=Sub;
  I64 i=0;
  return t[i](40,2)+t[1](2,2);
}
