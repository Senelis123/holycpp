class Item
{
  I64 v;
};

I64 Main()
{
  Item a[4];
  I64 i;
  for (i=0;i<4;i++)
    a[i].v=i*10;
  return a[0].v+a[3].v;
}
