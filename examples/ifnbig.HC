// The same class through a function pointer. A call through a pointer handed over
// one word for a twenty-four byte class and answered 9 where 6 was right.
class Big { I64 a,b,c; };
I64 Sum(Big q) { return q.a+q.b+q.c; }
I64 main() {
  Big b;
  b.a=1; b.b=2; b.c=3;
  I64 (*g)(Big);
  g=&Sum;
  return g(b);
}
