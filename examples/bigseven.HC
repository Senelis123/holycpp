// A class of twenty-four bytes as the seventh argument, past the six registers: the
// object sits in the caller's stack argument area and the callee copies it out.
class Big { I64 a,b,c; };
Big Make(I64 x) { Big r; r.a=x; r.b=x+1; r.c=x+2; return r; }
I64 Seven(I64 a,I64 b,I64 c,I64 d,I64 e,I64 f,Big q) {
  return a+b+c+d+e+f+q.a*10+q.b+q.c;
}
I64 main() { Big b=Make(1); return Seven(1,2,3,4,5,6,b); }
