I64 Main()
{
  I64 i,j,total;
  total=0;
  for (i=0,j=10;i<3;i++,j--)
    total=total+j-i;
  return total;
}
