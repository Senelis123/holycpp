// An unsigned value does not go through a signed divide, a signed shift or a
// signed compare. `u--` on a U64 is 18446744073709551615, and dividing that as
// -1 gave 0 where six quintillion was right; the high bit is a value, not a sign.
I64 main()
{
  U64 u=0;
  u--;
  U64 v=u/3;
  U64 r=u%3;
  U64 h=u>>63;
  I64 n=0;
  if (v>0)
    n+=20;
  if (r==0)
    n+=20;
  if (h==1)
    n+=2;
  return n;
}
