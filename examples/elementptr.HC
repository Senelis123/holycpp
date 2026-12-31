// `t+1` on an array of classes is a pointer to an element, not the array itself. The
// sum kept the array's type, so `(t+1)->v` was refused with "-> needs a pointer" -
// the shape a struct array is normally walked with.
class S
{
  I64 v;
};

I64 main()
{
  S t[3];
  (t+1)->v=40;
  (t+2)->v=2;
  return t[1].v+t[2].v;
}
