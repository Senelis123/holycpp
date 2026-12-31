class Cell
{
  I64 v;
};

class Grid
{
  I64 n;
  Cell cells[3];
};

I64 Main()
{
  Grid g;
  I64 i,total;
  g.n=3;
  total=0;
  for (i=0;i<3;i++) {
    g.cells[i].v=i+1;
    total=total+g.cells[i].v;
  }
  return total+g.n;
}
