// One program, twice: this file is the HolyC twin of calls_c.c, and both are
// linked against lib.c, which gcc compiled. The two runs must print the same.
class CS
{
  I64 a;
  F64 b;
};
class SI
{
  F64 a;
  I64 b;
};
class SS
{
  F64 a;
  F64 b;
};
class II
{
  I64 a;
  I64 b;
};
class W
{
  F64 v;
};
union U
{
  I64 a;
  F64 b;
};
class Holder
{
  F64 (*fp)(F64);
  I64 tag;
};

I64 add3(I64 a, I64 b, I64 c);
I64 takeint(I64 a);
F64 dmix(I64 a, F64 b);
F64 f9(F64 a,F64 b,F64 c,F64 d,F64 e,F64 f,F64 g,F64 h,F64 i);
F64 mix(I64 a,I64 b,I64 c,I64 d,I64 e,I64 f,I64 g,F64 x,F64 y);
CS mkcs(I64 a, F64 b);
I64 sumcs(CS s);
SI mksi(F64 a, I64 b);
F64 sumsi(SI s);
SS mkss(F64 a, F64 b);
F64 sumss(SS s);
II mkii(I64 a, I64 b);
I64 sumii(II s);
W mkw(F64 v);
F64 sumw(W w);
I64 sumu(U u);
F64 callholder(Holder h, F64 x);
F64 twice(F64 x);
F32 halff(F32 x);
F32 addf(F32 a, F32 b);
F32 f9f(F32 a,F32 b,F32 c,F32 d,F32 e,F32 f,F32 g,F32 h,F32 i);
F32 takef(F32 x);
I64 *alloclong(I64 v);

F64 Twice(F64 x)
{
  return x*2.0;
}

I64 main()
{
  "add3=%d takeint=%d\n", add3(1,2,3), takeint(77);
  "dmix=%f\n", dmix(2,1.5);
  "f9=%f\n", f9(1.0,2.0,3.0,4.0,5.0,6.0,7.0,8.0,9.0);
  "mix=%f\n", mix(1,2,3,4,5,6,7,1.5,2.5);
  CS s=mkcs(4,7.5);
  F64 other=dmix(2,1.5);
  "other=%f sumcs=%d\n", other, sumcs(s);
  SI si=mksi(1.5,2);
  "si=%f\n", sumsi(si);
  SS ss=mkss(1.5,2.25);
  "ss=%f\n", sumss(ss);
  II ii=mkii(3,4);
  "ii=%d\n", sumii(ii);
  W w=mkw(3.25);
  "w=%f\n", sumw(w);
  U u;
  u.a=7;
  "u=%d\n", sumu(u);
  F64 (*fp)(F64)=Twice;
  "ind=%f\n", fp(1.5);
  Holder h;
  h.fp=Twice;
  h.tag=5;
  "holder=%f\n", callholder(h,1.5);
  "halff=%f addf=%f takef=%f\n", halff(3.0), addf(1.5,2.25), takef(2.5);
  "f9f=%f\n", f9f(1.0,2.0,3.0,4.0,5.0,6.0,7.0,8.0,9.0);
  // A direct `printf` call, not the print statement: the same placement, spelled
  // out, and refused until now.
  printf("direct %d %f %d\n", 5, 2.5, 6);
  // A call whose result is assigned, through glibc's malloc: rsp has to be
  // 16-byte aligned at the call even though the destination is on the stack.
  I64 *ap;
  ap = alloclong(7);
  "alloc=%d\n", ap[0];
  // The C ABI converts an argument to the parameter's type at the call.
  "conv=%f %d %f %f\n", takef(3), takeint(1.9), dmix(2,3), addf(1,2);
  return 0;
}
