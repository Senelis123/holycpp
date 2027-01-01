// The C twin of indirect.HC. Same calls, same printed lines.
#include <stdio.h>
double dadd(double a, double b)
{
  return a + b;
}
double dsum(double a, double b, double c)
{
  return a + b + c;
}
double dhalf(float x)
{
  return x / 2.0;
}
long dplus(double x)
{
  return x + 1;
}
long msum(long a, long b, long c, long d, long e, long f, long g, long h)
{
  return a + b*2 + c*3 + d*4 + e*5 + f*6 + g*7 + h*8;
}
int main()
{
  double (*dp)(double,double) = dadd;
  printf("%f\n", dp(7,1.25));
  double (*dq)(double,double,double) = dsum;
  printf("%f\n", dq(1,2,3));
  double (*dh)(float) = dhalf;
  printf("%f\n", dh(5.0));
  long (*di)(double) = dplus;
  printf("%ld\n", di(2.75));
  long (*dm)(long,long,long,long,long,long,long,long) = msum;
  printf("%ld\n", dm(1,2,3,4,5,6,7,8));
  return 0;
}
