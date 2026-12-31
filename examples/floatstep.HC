// A compound step on a float is float arithmetic. `s+=0.5` added the bits of 0.5 to
// the bits of s: the first step only looked right because 0.0 is all zeros, and the
// second answered 0 where 2.0 was right.
I64 main()
{
  F64 s=0.0;
  s+=1.5;
  s+=0.5;
  return (I64)(s*21.0);
}
