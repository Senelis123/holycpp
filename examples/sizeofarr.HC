// `sizeof` of an array is its whole length, class element or not. Asking the class table
// first made `sizeof(t)` on `P t[3]` answer one class (16) where gcc answers 48, so a
// loop sized by `sizeof` walked a third of the way. The same program with gcc exits 80.
class P
{
  I64 x,y;
};

I64 main()
{
  P t[3];
  I64 a[4];
  return (I64)(sizeof(t)+sizeof(a));
}
