class Item
{
  I64 v;
};

I64 Main()
{
  Item arr[4];
  Item *p;
  I64 i;
  for (i=0;i<4;i++)
    arr[i].v=i*10;
  p=arr;
  return p[0].v+(p+2)->v+p[3].v;
}
