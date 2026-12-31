// An array member used as a value is its address, the way an array name is. Loading
// it read the array's first eight bytes as if they were the value, so `Sum(s.v,3)`
// handed the numbers 40 and 1 to the call as an address and it read garbage - a
// segfault here, and a plausible wrong number in a program that got lucky.
class S
{
  I64 v[3];
};

I64 Sum(I64 *a,I64 n)
{
  I64 i,s=0;
  for (i=0; i<n; i++)
    s+=a[i];
  return s;
}

I64 main()
{
  S s;
  s.v[0]=40;
  s.v[1]=1;
  s.v[2]=1;
  return Sum(s.v,3);
}
