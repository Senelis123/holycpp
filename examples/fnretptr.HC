// A function that returns a function pointer: the name carries its own parameter
// list, then the declarator's paren, then the signature of what it returns. The
// call `Pick()(21)` goes through the pointer the function handed back.
I64 Twice(I64 x)
{
  return x*2;
}
I64 (*Pick())(I64)
{
  return Twice;
}
I64 Apply(I64 (*f)(I64),I64 v)
{
  return f(v);
}
I64 main()
{
  if(Pick()(21)!=42) return 1;
  if(Apply(Pick(),21)!=42) return 2;
  I64 (*p)(I64)=Pick();
  if(p(2)!=4) return 3;
  return 42;
}
