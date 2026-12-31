// An array of pointers is one pointer per element. Sizing it as a single pointer gave
// the local eight bytes of frame for `P *arr[2]`, so `arr[1]` wrote over the variable
// declared before it and every read through it returned that variable's first field.
// The same program built with gcc exits 42.
class P
{
  I64 x,y;
};

I64 main()
{
  P a;
  P b;
  P *arr[2];
  a.x=1; a.y=2;
  b.x=3; b.y=39;
  arr[0]=&a;
  arr[1]=&b;
  return arr[1]->x+arr[1]->y;
}
