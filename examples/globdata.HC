// A global's initialiser is data. Every shape the emitter did not recognise used
// to be written as zeros, so `P g[3]={1,2,3,4,5,6}` was all zero and the program
// ran with the wrong numbers. A class, an array of words, a string and a partial
// list are folded from the source here; the same program built with gcc exits 170.
class P
{
  I64 x,y;
};

P one={7,8};
I64 a[3]={1,2,3};
U8 s[]="hi";
F64 f=1.5;
I64 partial[4]={9};

I64 main()
{
  return one.x*6+one.y+(a[0]+a[1]+a[2])+s[0]+(I64)f+partial[0];
}
