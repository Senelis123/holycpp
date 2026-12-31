I64 Main()
{
  I64 i, total;
  i=0;
  total=0;
again:
  total=total+i;
  i++;
  if (i<4)
    goto again;
  return total;
}
