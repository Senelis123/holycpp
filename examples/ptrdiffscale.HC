// `q-p` is a count of elements, not an address. The result kept the pointer type,
// so a constant added to it was scaled by the element size again: (q-p)+2 was 19
// where 5 was right, and a wrong answer that still looks plausible is the worst
// kind. This is the shape that found it.
I64 main()
{
  I64 a[6];
  I64 i;
  for (i=0; i<6; i++)
    a[i]=i*2;
  I64 *p=&a[4];
  I64 *q=&a[1];
  return (p-q)*10+2;
}
