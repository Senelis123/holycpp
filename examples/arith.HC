// HolyC arithmetic is C's: division truncates toward zero, so -7/2 is -3 and
// -7%2 is -1; a right shift on a signed value keeps its sign and on an unsigned
// one fills with zeros; a narrow local wraps at its own width.
I64 main()
{
  if(-7/2!=-3) return 1;
  if(-7%2!=-1) return 2;
  if(7/-2!=-3) return 3;
  if(-7%-2!=-1) return 4;
  if((-1)>>1!=-1) return 5;
  I64 a=-8;
  if(a>>1!=-4) return 6;
  U64 u=0xFFFFFFFFFFFFFFFF;
  if(u>>60!=15) return 7;
  if(!(u>0)) return 8;
  if((I64)u>=0) return 9;
  U8 c=255;
  c=c+1;
  if(c!=0) return 10;
  I8 s=-1;
  if(s!=-1) return 11;
  return 42;
}
