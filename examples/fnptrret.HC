// A class of more than sixteen bytes returned through a function pointer. The call
// takes a hidden pointer in rdi, the way a direct call does, and the callee writes the
// result through it; without that the assignment was refused outright ("a class of 24
// bytes cannot be assigned from a single value"). The same program with gcc exits 42.
class Big
{
  I64 a,b,c;
};

Big Make(I64 x)
{
  Big r;
  r.a=x; r.b=x*2; r.c=x*3;
  return r;
}

I64 main()
{
  Big t[2];
  Big (*f)(I64)=Make;
  t[1]=f(7);
  return t[1].a+t[1].b+t[1].c;
}
