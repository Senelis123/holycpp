// A float next to an integer. `y*12` put 12's bit pattern in the register and the
// multiply read it as a double, and `I64 i=x;` kept the double's bits instead of the
// number, so a program that should answer 36 answered 0. The same program built with
// gcc exits 36.
I64 main()
{
  F64 x=3.5;
  I64 i=x;
  F64 y=i;
  return (I64)(y*12);
}
