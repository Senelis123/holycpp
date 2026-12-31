// A local initialiser list in braces. `I64 a[3]={1,2,3};` and `P t[2]={1,2,3,4};`
// were refused; the values are the ones the global emitter folds, stored into the
// frame slot, so a local array starts with what the source wrote. The same program
// built with gcc exits 61.
class P
{
  I64 x,y;
};

I64 main()
{
  P t[2]={1,2,3,4};
  I64 a[3]={10,20,12};
  return t[0].x*10+t[0].y+t[1].x+t[1].y+a[0]+a[1]+a[2];
}
