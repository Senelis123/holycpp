// `dx` and `dy` are ordinary globals in TempleOS demos and also x86-64 register
// names, so the assembler reads `[rip+dx]` as an address it cannot form. A global
// whose name collides with a register has to be emitted under another name.
I64 dx, dy;

U0 Move(I64 x, I64 y)
{
  dx=dx+x;
  dy=dy+y;
}

I64 Main()
{
  dx=1;
  dy=2;
  Move(4,8);
  return dx+dy;
}
