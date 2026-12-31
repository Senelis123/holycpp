I64 Main()
{
  I64 i, j, total;
  total=0;
  for (i=0;i<3;i++) {
    for (j=0;j<3;j++) {
      if (j==1)
	continue;
      total=total+1;
    }
    if (i==1)
      continue;
    total=total+10;
  }
  return total;
}
