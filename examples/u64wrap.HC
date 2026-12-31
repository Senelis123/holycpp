// A literal too large for the signed range is the unsigned value, not zero: a
// 64-bit all-ones constant stored as 0 made `v+2` answer 2 instead of 1.
U64 g=0xFFFFFFFFFFFFFFFF;
I64 main()
{
  U64 v=0xFFFFFFFFFFFFFFFF;
  v=v+2;
  if(v!=1) return 1;
  if(g+2!=1) return 2;
  U64 k=0x8000000000000000;
  if(k+0x8000000000000000!=0) return 3;
  if(9223372036854775807+1!=0x8000000000000000) return 4;
  return 42;
}
