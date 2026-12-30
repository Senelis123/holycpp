// Comma expressions, prefix increment, and an assembly instruction as a
// statement. Exits with 16.
I64 Main()
{
  I64 a=5,b;
  PUSHFD
  b=++a;
  b=b+(--a);
  POPFD
  return a+b;
}
