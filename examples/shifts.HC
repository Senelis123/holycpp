I64 Main()
{
  I64 a;
  a=-16;
  if ((a>>2) != -4)
    return 1;
  if ((1<<40) != 1099511627776)
    return 2;
  if ((-1>>63) != -1)
    return 3;
  return 42;
}
