// A row of a two-dimensional array is an address, not a number: `a+1` moves one
// whole row, and `*(a+1)` is that row. Reading the row's first element there made
// the next `+2` treat a number as a pointer.
I64 main()
{
  I64 a[3][4];
  I64 i,j;
  for(i=0;i<3;i++)
    for(j=0;j<4;j++)
      a[i][j]=i*4+j;
  return *(*(a+1)+2);
}
