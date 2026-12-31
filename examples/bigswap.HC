// A class of twenty-four bytes passed in and returned by the same function, both
// through memory: the argument on the caller's stack, the result through a hidden
// pointer. The class comes back rotated, so a lost word shows up as a wrong digit.
class Big { I64 a,b,c; };
Big Rot(Big q) {
  Big r;
  r.a=q.c; r.b=q.a; r.c=q.b;
  return r;
}
I64 main() {
  Big b;
  b.a=1; b.b=2; b.c=3;
  Big c=Rot(b);
  return c.a*100+c.b*10+c.c;
}
