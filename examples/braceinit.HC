// A local class started from braces is the brace form of the initialiser the global
// emitter already folds: a class of words, a class with an array member, a class inside
// a class, an array of classes. All of them were refused outright with "an initializer
// list is not supported by the backend yet".
class S
{
  I64 a,b;
};

class T
{
  S s;
  I64 k;
};

I64 main()
{
  S p={40,2};
  T t={{1,1},38};
  return p.a+p.b+t.s.a+t.s.b+t.k-40;
}
