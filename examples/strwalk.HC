I64 Main()
{
  U8 *s;
  I64 n;
  s="hello";
  n=0;
  while (*s) {
    n++;
    s++;
  }
  return n;
}
