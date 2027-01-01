// Seven arguments go past the six registers the platform passes in, and a class
// takes two of them, so the split between registers and the stack has to match
// the callee's own view of its parameters - in a direct call and through a
// function pointer alike.
class Two
{
  I64 x,y;
};
I64 Seven(I64 a,I64 b,I64 c,I64 d,I64 e,I64 f,I64 g)
{
  return a+b+c+d+e+f+g;
}
I64 Mixed(I64 a,Two t,I64 b,I64 c,I64 d,I64 e,I64 f)
{
  return a+t.x+t.y+b+c+d+e+f;
}
I64 main()
{
  if(Seven(1,2,3,4,5,6,7)!=28) return 1;
  if(Seven(Seven(1,1,1,1,1,1,1),2,3,4,5,6,7)!=34) return 2;
  Two t;
  t.x=10;
  t.y=20;
  if(Mixed(1,t,2,3,4,5,6)!=51) return 3;
  I64 (*fp)(I64,I64,I64,I64,I64,I64,I64)=Seven;
  if(fp(1,2,3,4,5,6,7)!=28) return 4;
  return 42;
}
