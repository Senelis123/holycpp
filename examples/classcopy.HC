// A class of nine to sixteen bytes is two words, and a copy has to read both. Storing
// the second register without loading it wrote whatever the last instruction left
// there, so `b=a` gave a `b` whose first field was right and whose second was not.
// The same program built with gcc exits 42.
class P
{
  I64 x,y;
};

I64 main()
{
  P a;
  P b;
  a.x=40;
  a.y=2;
  b=a;
  return b.x+b.y;
}
