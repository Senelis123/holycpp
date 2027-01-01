// A call that leaves trailing arguments out takes the declared defaults: the
// parameters it does not name are filled from the declaration, not left as
// whatever the registers happened to hold.
I64 Add(I64 a,I64 b=40,I64 c=2)
{
  return a+b+c;
}
I64 main()
{
  if(Add(0)!=42) return 1;
  if(Add(0,1)!=3) return 2;
  if(Add(0,1,1)!=2) return 3;
  return 42;
}
