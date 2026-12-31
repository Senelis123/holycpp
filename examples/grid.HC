// Two dimensions, not one. A type kept a single array slot, so the second pair of
// brackets vanished: `I64 grid[3][4]` stepped eight bytes a row instead of
// thirty-two, and `Panel *panels[Y][X]` indexed twice read as the class itself
// instead of a pointer to it.
class P
{
  I64 x,y;
};

I64 grid[3][4];
P pts[2][3];

I64 SumP(P q)
{
  return q.x+q.y;
}

I64 main()
{
  I64 i,j;
  for (i=0;i<3;i++)
    for (j=0;j<4;j++)
      grid[i][j]=i*10+j;
  for (i=0;i<2;i++)
    for (j=0;j<3;j++) {
      pts[i][j].x=i*100+j;
      pts[i][j].y=1;
    }
  return (grid[1][2]+grid[2][3]+SumP(pts[1][2])) % 251;
}
