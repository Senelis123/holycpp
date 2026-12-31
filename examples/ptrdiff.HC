class Item
{
  I64 v;
};

I64 Main()
{
  Item arr[4];
  Item *p;
  Item *q;
  p=arr;
  q=p+3;
  return ToI64(q-p);
}
