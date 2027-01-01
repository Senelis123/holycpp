// F64 is IEEE double end to end: division truncates toward zero on the way to an
// integer, ten additions of 0.1 do not reach 1.0, -0.0 equals 0.0, and a double
// divided and multiplied back can land exactly on 1.0.
F64 Halve(F64 x)
{
  return x/2.0;
}
class Fp
{
  F64 x,y;
};
I64 main()
{
  F64 a=1.5;
  F64 b=2.25;
  if(a+b!=3.75) return 1;
  if(b-a!=0.75) return 2;
  if(a*b!=3.375) return 3;
  if(Halve(5.0)!=2.5) return 4;
  if((I64)(-1.7)!=-1) return 5;
  if((I64)2.9!=2) return 6;
  if((F64)7!=7.0) return 7;
  if(!(3.5>2.5)) return 8;
  Fp p;
  p.x=0.5;
  p.y=1.25;
  if(p.x+p.y!=1.75) return 9;
  I64 i=3;
  if(i*0.5!=1.5) return 10;
  F64 arr[3];
  arr[0]=0.25;
  arr[1]=0.5;
  arr[2]=0.75;
  if(arr[0]+arr[1]+arr[2]!=1.5) return 11;
  F64 sum=0.0;
  for(i=0;i<10;i++) sum+=0.1;
  if(sum==1.0) return 12;
  if(sum>1.0) return 13;
  if(!(sum>0.9999)) return 14;
  F64 d=1.0/3.0;
  if(d*3.0!=1.0) return 15;
  F64 neg=-0.0;
  if(neg!=0.0) return 16;
  if((I64)1e18!=1000000000000000000) return 17;
  return 42;
}
