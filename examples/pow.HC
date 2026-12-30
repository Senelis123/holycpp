// `2.0`5.0` is a real power, not a bit operation: it goes to libm's pow and
// comes back as a double. Exits with 32.
I64 Main()
{
  F64 v;
  v=2.0`5.0;
  return (I64)v;
}
