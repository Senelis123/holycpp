U0 Sort(I64 *a, I64 n)
{
  I64 i, j, t;
  for (i=0;i<n-1;i++)
    for (j=0;j<n-1-i;j++)
      if (a[j]>a[j+1]) {
	t=a[j];
	a[j]=a[j+1];
	a[j+1]=t;
      }
}

I64 Main()
{
  I64 a[5];
  I64 i;
  a[0]=5;
  a[1]=3;
  a[2]=9;
  a[3]=1;
  a[4]=7;
  Sort(a,5);
  for (i=0;i<5;i++)
    if (a[i]!=i*2+1)
      return 1;
  return 42;
}
