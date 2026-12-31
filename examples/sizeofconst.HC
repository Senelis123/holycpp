// `sizeof(Class)` in a constant expression: the size is known once the class is
// laid out, so an array dimension written with it has a value.
class Pair
{
  I64 a;
  I64 b;
};

I64 Main()
{
  U8 buf[sizeof(Pair)];
  buf[0]=1;
  buf[15]=2;
  return buf[0]+buf[15]+sizeof(Pair);
}
