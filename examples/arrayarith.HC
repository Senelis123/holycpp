// An array name decays to a pointer to its element, so `t+1` on an array of classes
// moves one class. Adding one to the address instead landed inside `t[0]`, and the
// store through the result went there while the read looked at `t[1]`. The same
// program built with gcc exits 42.
class P
{
  I64 x,y;
};

P t[2];

I64 main()
{
  P *q=t+1;
  q->x=42;
  return t[1].x;
}
