// Enum constants are numbers, not storage: `A=40` with no initialiser after it
// counts on from the one before, and `1<<4` is folded the same way.
enum {A=40, B};
enum EColor {RED=1<<4, GREEN};
I64 main()
{
  I64 a[B*20];
  a[0]=A;
  a[B*20-1]=2;
  switch(GREEN)
  {
    case RED: return 1;
    case GREEN: return a[0]+a[B*20-1];
  }
  return 3;
}
