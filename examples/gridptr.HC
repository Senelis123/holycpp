// A two-dimension array of pointers. The second index loaded the pointer in
// `grid[1][0]` and stepped from that instead of taking the address of the slot, so the
// store went into memory the program never owned. An array base gives its element's
// address; only a pointer base is loaded. The same program with gcc exits 42.
class P
{
  I64 x,y;
};

I64 main()
{
  P b;
  P *grid[2][2];
  b.x=40;
  b.y=2;
  grid[1][1]=&b;
  return grid[1][1]->x+grid[1][1]->y;
}
