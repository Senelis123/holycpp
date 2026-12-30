I64 Sum(I64 *v,I64 n)
{
  I64 i, total;
  total=0;
  for (i=0;i<n;i++)
    total=total+v[i];
  return total;
}

I64 Main()
{
  I64 v[5];
  I64 i;
  for (i=0;i<5;i++)
    v[i]=i*i;
  return Sum(v,5);
}
