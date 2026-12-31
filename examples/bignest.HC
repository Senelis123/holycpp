// A class with a class inside it, twenty-four bytes, returned by value and passed by
// value. The inner class is the first sixteen bytes, which is exactly the size that
// still goes in two registers, so this is the shape that mixes both rules.
class In { I64 x,y; };
class Out { In i; I64 z; };
Out Make(I64 a) { Out o; o.i.x=a; o.i.y=a+1; o.z=a+2; return o; }
I64 Sum(Out o) { return o.i.x*100+o.i.y*10+o.z; }
I64 main() { Out o=Make(4); return Sum(o); }
