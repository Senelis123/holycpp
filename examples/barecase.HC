// `case:` with no value is one more than the case before it, starting at zero, and
// it is not the default arm. `Demo/NullCase.HC` in TempleOS says so in a comment.
// Reading it as `default` gave four arms one label, which is silently wrong code.
I64 Pick(I64 n)
{
  switch (n) {
    case: return 1;
    case: return 2;
    case: return 4;
    case 10: return 8;
    case: return 16;
    default: return 32;
  }
}

I64 Main()
{
  I64 total;
  total=0;
  total=total+Pick(0);
  total=total+Pick(1);
  total=total+Pick(2);
  total=total+Pick(10);
  total=total+Pick(11);
  total=total+Pick(9);
  return total;
}
