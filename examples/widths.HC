// A narrow value lives at its own width. A U8, U16, U32 or I32 local was stored and
// loaded as a whole word, so the slot's upper bytes kept an older value: -1 in a U8
// compared unequal to 255, a 32-bit wrap looked positive, and a U32 kept bits above
// its 32nd. All three are silent wrong answers.
I64 main()
{
  U8 b=-1;
  I32 i=2147483647;
  U32 u=0x1FFFFFFFF;
  I64 n=0;
  if (b==255)
    n+=20;
  i+=1;
  if (i<0)
    n+=20;
  if ((I64)(u>>28)==15)
    n+=2;
  return n;
}
