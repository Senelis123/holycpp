// A cast to a pointer of a class. `(A *)&b` was a parse error unless the type was a
// built-in, so the one shape that lets a program read a prefix of a class - what
// TempleOS does with its linked lists - could not be written at all. The same program
// built with gcc exits 42.
class A
{
  I64 v;
};

class B
{
  I64 v,w;
};

I64 main()
{
  B b;
  b.v=40;
  b.w=2;
  A *a=(A *)&b;
  return a->v+b.w;
}
