// A 32-bit operation happens at 32 bits in C. `U32 a=4000000000,b=1000000000; a+b` is
// 705032704 and not five billion, and an `I32` sum wraps to a negative. The result is
// cut back to its own width before anything wider reads it; both answers here are the
// ones the same program gives when gcc builds it.
I64 main()
{
  U32 a=4000000000;
  U32 b=1000000000;
  I64 c=a+b;
  I32 d=2000000000;
  I64 e=d+d;
  return (I64)(c%251)+((I64)(e%251)+251)%251;
}
