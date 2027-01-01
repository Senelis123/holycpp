// An argument the caller leaves out takes the default the declaration gives it:
// `Touch(name,"",,datetime)` is HolyC for "use the declared default here". The
// hole used to be a zero, which is a silent wrong answer whenever the default
// is anything else.
I64 Total(I64 a,I64 b=40,I64 c=2)
{
  return a+b+c;
}
I64 main()
{
  if(Total(0,,2)!=42) return 1;
  if(Total(0,1,1)!=2) return 2;
  return 42;
}
