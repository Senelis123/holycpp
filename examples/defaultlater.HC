// A function is often declared twice: once where its default is written, and
// again where its body is. The default can come from either declaration, and
// `B` has a value at the call because the file defines it before the call.
I64 Add(I64 a,I64 b=B,I64 c=2);
#define B 40
I64 Add(I64 a,I64 b,I64 c)
{
  return a+b+c;
}
I64 main()
{
  if(Add(0)!=42) return 1;
  if(Add(0,1)!=3) return 2;
  return 42;
}
