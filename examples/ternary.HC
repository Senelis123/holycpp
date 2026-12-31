// `a ? b : c` is a branch that leaves one of two values in rax. It is in the language
// plan and HolyC inherits it from C, but the backend refused it outright until now.
// The same program built with gcc exits 42.
I64 Pick(I64 a,I64 b)
{
  return a>b ? a : b;
}

I64 main()
{
  I64 k=2;
  I64 m=k>1 ? 40 : 0;
  return m+Pick(2,1);
}
