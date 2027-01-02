#include <stdlib.h>

/* The C side of the ABI check: compiled by gcc, called from a HolyC program
   and from an identical C program. Whatever the two callers print must match,
   which makes gcc itself the oracle for the calling convention. */
typedef struct { long a; double b; } CS;
typedef struct { double a; long b; } SI;
typedef struct { double a; double b; } SS;
typedef struct { long a; long b; } II;
typedef struct { long a; double b; long c; } T;
typedef struct { long *p; long n; } P;
typedef struct { unsigned char b[3]; double d; } M;
typedef struct { unsigned char b[15]; } P15;
typedef struct { long a; unsigned char b; } N;
typedef struct { double v; } W;
typedef union { long a; double b; } U;
typedef struct { long *p; long *q; } PP;
typedef struct { long a; } Inner;
typedef struct { Inner in; double d; } Nest;
typedef struct { double v[2]; } DV;
typedef struct { long a[2]; } IV;
typedef struct { double (*fp)(double); long tag; } Holder;
typedef struct { long a; } Inner16;
typedef struct { Inner16 in; long b; } N16;

long add3(long a, long b, long c){ return a+b+c; }
long takeint(long a){ return a+1; }
double dmix(long a, double b){ return a + b*2; }
double f9(double a,double b,double c,double d,double e,double f,double g,double h,double i){
  return a+b+c+d+e+f+g+h+i;
}
double mix(long a,long b,long c,long d,long e,long f,long g,double x,double y){
  return (double)(a+b+c+d+e+f+g) + x*10.0 + y*100.0;
}
CS mkcs(long a, double b){ CS s; s.a=a; s.b=b; return s; }
long sumcs(CS s){ return s.a + (long)s.b; }
SI mksi(double a, long b){ SI s; s.a=a; s.b=b; return s; }
double sumsi(SI s){ return s.a + (double)s.b; }
SS mkss(double a, double b){ SS s; s.a=a; s.b=b; return s; }
double sumss(SS s){ return s.a + s.b; }
II mkii(long a, long b){ II s; s.a=a; s.b=b; return s; }
long sumii(II s){ return s.a + s.b; }
T mkt(long a, double b, long c){ T t; t.a=a; t.b=b; t.c=c; return t; }
double sumt(T t){ return t.a + t.b + t.c; }
P mkp(long *p, long n){ P q; q.p=p; q.n=n; return q; }
long sump(P q){ return *q.p + q.n; }
M mkm(unsigned char b, double d){ M m; m.b[0]=b; m.b[1]=0; m.b[2]=0; m.d=d; return m; }
double summ(M m){ return m.b[0] + m.d; }
P15 mkp15(unsigned char v){ P15 p; int i; for(i=0;i<15;i++) p.b[i]=v; return p; }
long firstb(P15 p){ return p.b[0] + p.b[14]; }
long sumn(N n){ return n.a + n.b; }
long mid(long a,long b,long c,long d,long e,long f,long g,CS s,long h){
  return a+b+c+d+e+f+g + s.a + (long)s.b + h;
}
W mkw(double v){ W w; w.v=v; return w; }
double sumw(W w){ return w.v*2.0; }
long sumu(U u){ return u.a; }
long sumpp(PP x){ return *x.p + *x.q; }
PP mkpp(long *p, long *q){ PP x; x.p=p; x.q=q; return x; }
double sumnest(Nest n){ return (double)n.in.a + n.d; }
Nest mknest(long a, double d){ Nest n; n.in.a=a; n.d=d; return n; }
double twice(double x){ return x*2.0; }
DV mkdv(double x, double y){ DV d; d.v[0]=x; d.v[1]=y; return d; }
double sumdv(DV d){ return d.v[0] + d.v[1]; }
IV mkiv(long x, long y){ IV d; d.a[0]=x; d.a[1]=y; return d; }
long sumiv(IV d){ return d.a[0] + d.a[1]; }
long five(CS s, long a, long b, long c, long d, long e){
  return s.a + (long)s.b + a + b + c + d + e;
}
long six(CS s, long a, long b, long c, long d, long e, long f){
  return s.a + (long)s.b + a + b + c + d + e + f;
}
double callholder(Holder h, double x){ return h.fp(x) + (double)h.tag; }
T both(T t, long x){ T r; r.a=t.a+x; r.b=t.b; r.c=t.c; return r; }
N16 mkn16(long a, long b){ N16 n; n.in.a=a; n.b=b; return n; }
long sumn16(N16 n){ return n.in.a + n.b; }

/* An `F32` is the C ABI's four-byte float in a vector register, and these are
   the shapes that read it there: one float in, one float back, two floats, and
   nine of them so the ninth goes on the stack. */
float halff(float x){ return x/2.0f; }
float addf(float a, float b){ return a+b; }
float f9f(float a,float b,float c,float d,float e,float f,float g,float h,float i){
  return a+b+c+d+e+f+g+h+i;
}
float takef(float x){ return x*3.0f; }

/* A pointer returned through glibc's malloc: the call that first showed rsp was
   eight bytes off 16 at a call whose result is assigned, which faults inside
   malloc's aligned move. */
long *alloclong(long v){ long *p = (long *)malloc(sizeof(long)); *p = v; return p; }

/* A class of more than sixteen bytes has no registers to travel in: the caller
   passes the address of a copy, and a function that returns one writes through a
   pointer the caller supplies. These are the shapes that read that path - a value
   in, a value back, a value between two integer arguments, a value beside a float,
   and a value returned from one call straight into another. */
typedef struct { long a, b, c; } Big;
Big mkbig(long a, long b, long c){ Big x; x.a=a; x.b=b; x.c=c; return x; }
long sumbig(Big x){ return x.a + x.b + x.c; }
long bigmid(long p, Big x, long q){ return p + x.a + x.b + x.c + q; }
Big bigadd(Big x, long d){ Big r; r.a=x.a+d; r.b=x.b+d; r.c=x.c+d; return r; }
double bigf(Big x, double f){ return (double)(x.a+x.b+x.c) + f; }
