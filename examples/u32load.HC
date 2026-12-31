// A four-byte load is signed or unsigned by its own type. `U32 v=4000000000;` read back
// with a sign extension became -294967296, so a switch on it matched no case and a
// comparison against a large constant was false. The same program with gcc exits 42.
class W
{
  U32 v;
};

U32 g=4000000000;

I64 main()
{
  W w;
  w.v=4000000000;
  I64 a=(w.v>3000000000) ? 20 : 0;
  I64 b=(g>3000000000) ? 22 : 0;
  return a+b;
}
