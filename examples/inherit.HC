// A class that extends another starts at the end of its parent, and a field written
// after an anonymous union keeps its own offset. Both were wrong at some point
// tonight, and both are silent: the code compiles and reads the wrong bytes.
class Base
{
  I64 tag;
};

class Middle:Base
{
  I64 first;
  union
  {
    I64 wide;
    U8  bytes[8];
  };
  I64 last;
};

I64 Main()
{
  Middle m;
  m.tag=1;
  m.first=2;
  m.wide=3;
  m.last=4;
  return m.tag+m.first+m.wide+m.last;
}
