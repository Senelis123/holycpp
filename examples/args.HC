// Eight arguments and a goto loop.
//
// The System V calling convention passes the first six arguments in registers and
// the rest on the stack; this program checks that the seventh and eighth arrive
// where the callee expects them. `goto` and a label are compiled too. Exits 81.
I64 Add8(I64 a,I64 b,I64 c,I64 d,I64 e,I64 f,I64 g,I64 h)
{
  return a+b+c+d+e+f+g+h;
}

I64 Main()
{
  I64 i=0,total=0;
loop:
  total=total+i;
  i++;
  if (i<10) goto loop;
  return total+Add8(1,2,3,4,5,6,7,8);
}
