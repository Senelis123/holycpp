// Anonymous unions share one address, which is the whole point of them.
// Exits with 258 & 0xFF = 2: the bytes written through the I64 are the bytes
// read back through the U8 array.
class U
{
  union
  {
    I64 wide;
    U8  bytes[8];
  };
}

I64 Main()
{
  U u;
  u.wide=258;
  return u.bytes[0]+u.bytes[1]*256;
}
