// A pointer to a pointer: `I64 **pp=&p` holds the address of a pointer variable,
// so `**pp` is the value two dereferences away, and writing through it writes the
// variable the inner pointer names.
I64 *id(I64 *p)
{
  return p;
}
I64 main()
{
  I64 x=42;
  I64 *p=&x;
  I64 **pp=&p;
  if(**pp!=42) return 1;
  **pp=7;
  if(x!=7) return 2;
  *pp=&x;
  if(**pp!=7) return 3;
  I64 a[3];
  a[0]=1;
  a[1]=2;
  a[2]=3;
  if(id(&a[2])-&a[0]!=2) return 4;
  if(*id(&x)!=7) return 5;
  return 42;
}
