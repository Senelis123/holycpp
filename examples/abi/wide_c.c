#include <stdio.h>
typedef struct { long a; double b; long c; } T;
typedef struct { long *p; long n; } P;
typedef struct { unsigned char b[3]; double d; } M;
typedef struct { unsigned char b[15]; } P15;
typedef struct { long a; unsigned char b; } N;
typedef struct { long a; double b; } CS;
T mkt(long a, double b, long c);
double sumt(T t);
P mkp(long *p, long n);
long sump(P q);
M mkm(unsigned char b, double d);
double summ(M m);
P15 mkp15(unsigned char v);
long firstb(P15 p);
long sumn(N n);
long mid(long a,long b,long c,long d,long e,long f,long g,CS s,long h);
long g=9;
int main(){
  T t=mkt(1,2.5,3);
  printf("t=%f\n", sumt(t));
  P q=mkp(&g,4);
  printf("p=%d\n", sump(q));
  M m=mkm(7,0.5);
  printf("m=%f\n", summ(m));
  P15 p15=mkp15(3);
  printf("p15=%d\n", firstb(p15));
  N n; n.a=10; n.b=5;
  printf("n=%d\n", sumn(n));
  CS s; s.a=100; s.b=2.5;
  printf("mid=%d\n", mid(1,2,3,4,5,6,7,s,8));
  printf("%f %f %f %f %f %f %f %f %f\n", 1.0,2.0,3.0,4.0,5.0,6.0,7.0,8.0,9.0);
  return 0;
}
