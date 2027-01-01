// The shapes that do not fit in two registers: a class through memory, a class
// holding a pointer, a class of fifteen bytes, and a call whose integer
// registers run out before its class argument does.
class T
{
  I64 a;
  F64 b;
  I64 c;
};
class P
{
  I64 *p;
  I64 n;
};
class M
{
  U8 b[3];
  F64 d;
};
class P15
{
  U8 b[15];
};
class N
{
  I64 a;
  U8 b;
};
class CS
{
  I64 a;
  F64 b;
};
class PP
{
  I64 *p;
  I64 *q;
};
class Inner
{
  I64 a;
};
class Nest
{
  Inner in;
  F64 d;
};

T mkt(I64 a, F64 b, I64 c);
F64 sumt(T t);
P mkp(I64 *p, I64 n);
I64 sump(P q);
M mkm(U8 b, F64 d);
F64 summ(M m);
P15 mkp15(U8 v);
I64 firstb(P15 p);
I64 sumn(N n);
I64 mid(I64 a,I64 b,I64 c,I64 d,I64 e,I64 f,I64 g,CS s,I64 h);
PP mkpp(I64 *p, I64 *q);
I64 sumpp(PP x);
Nest mknest(I64 a, F64 d);
F64 sumnest(Nest n);

I64 g=9;

I64 main()
{
  T t=mkt(1,2.5,3);
  "t=%f\n", sumt(t);
  P q=mkp(&g,4);
  "p=%d\n", sump(q);
  M m=mkm(7,0.5);
  "m=%f\n", summ(m);
  P15 p15=mkp15(3);
  "p15=%d\n", firstb(p15);
  N n;
  n.a=10;
  n.b=5;
  "n=%d\n", sumn(n);
  CS s;
  s.a=100;
  s.b=2.5;
  "mid=%d\n", mid(1,2,3,4,5,6,7,s,8);
  PP pp=mkpp(&g,&g);
  "pp=%d\n", sumpp(pp);
  Nest nest=mknest(5,1.5);
  "nest=%f\n", sumnest(nest);
  "%f %f %f %f %f %f %f %f %f\n", 1.0,2.0,3.0,4.0,5.0,6.0,7.0,8.0,9.0;
  return 0;
}
