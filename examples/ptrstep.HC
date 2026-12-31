// `p+=2` on a pointer moves two elements, not two bytes. The compound path added the
// number as it stood, so `p+=2` on an `I64 *` landed inside the first element and read
// a zero where the third value was. The same program built with gcc exits 42.
I64 main()
{
  I64 a[3]={1,2,3};
  I64 *p=&a[0];
  p+=2;
  return *p+39;
}
