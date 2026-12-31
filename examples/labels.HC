// The same label name twice in one function, which `Compiler/PrsExp.HC` does inside
// a switch. Each definition needs its own assembler label, and a `goto` must reach
// the one written before it.
I64 Main()
{
  I64 n, total;
  n=0;
  total=0;
  again:
  n=n+1;
  if (n<3)
    goto again;
  total=total+n;
  again:
  total=total+10;
  return total;
}
