#include <stdio.h>
typedef struct { long a; double b; } CS;
typedef struct { double a; long b; } SI;
typedef struct { double a; double b; } SS;
typedef struct { long a; long b; } II;
typedef struct { double v; } W;
typedef union { long a; double b; } U;
long add3(long a, long b, long c);
long takeint(long a);
double dmix(long a, double b);
double f9(double a,double b,double c,double d,double e,double f,double g,double h,double i);
double mix(long a,long b,long c,long d,long e,long f,long g,double x,double y);
CS mkcs(long a, double b);
long sumcs(CS s);
SI mksi(double a, long b);
double sumsi(SI s);
SS mkss(double a, double b);
double sumss(SS s);
II mkii(long a, long b);
long sumii(II s);
W mkw(double v);
double sumw(W w);
long sumu(U u);
double Twice(double x){ return x*2.0; }
int main(){
  printf("add3=%d takeint=%d\n", add3(1,2,3), takeint(77));
  printf("dmix=%f\n", dmix(2,1.5));
  printf("f9=%f\n", f9(1.0,2.0,3.0,4.0,5.0,6.0,7.0,8.0,9.0));
  printf("mix=%f\n", mix(1,2,3,4,5,6,7,1.5,2.5));
  CS s=mkcs(4,7.5);
  double other=dmix(2,1.5);
  printf("other=%f sumcs=%d\n", other, sumcs(s));
  SI si=mksi(1.5,2);
  printf("si=%f\n", sumsi(si));
  SS ss=mkss(1.5,2.25);
  printf("ss=%f\n", sumss(ss));
  II ii=mkii(3,4);
  printf("ii=%d\n", sumii(ii));
  W w=mkw(3.25);
  printf("w=%f\n", sumw(w));
  U u; u.a=7;
  printf("u=%d\n", sumu(u));
  double (*fp)(double)=Twice;
  printf("ind=%f\n", fp(1.5));
  return 0;
}
