U0 Copy(U8 *dst, U8 *src, I64 n)
{
  I64 i;
  for (i=0;i<n;i++)
    dst[i]=src[i];
}

I64 Main()
{
  U8 a[6];
  U8 b[6];
  I64 i, sum;
  a[0]='h';
  a[1]='e';
  a[2]='l';
  a[3]='l';
  a[4]='o';
  a[5]=0;
  Copy(b,a,6);
  sum=0;
  for (i=0;i<5;i++)
    sum=sum+b[i];
  return sum-500;
}
