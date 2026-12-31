// HolyC's print statement is a varargs call to the host's printf: the format in the
// first argument, the rest on the stack and in registers the way the C ABI wants.
I64 Main()
{
  I64 a;
  a=40;
  "HolyC++ varargs %d %d\n",a+2,a-2;
  return 42;
}
