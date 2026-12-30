// Compound assignment and break inside a switch.
//
// HolyC writes `a/=b` and `c<<=4` the way C does, and a `break` in a switch arm
// leaves the switch. Both are compiled here and the answer is checked: this
// program exits with 77.
I64 Main()
{
  I64 a=100,b=7,c=3,d=1;
  a/=b;		//14
  b%=c;		//1
  c<<=4;	//48
  d^=5;		//4
  I64 s=0;
  switch [b] {
    case 1: s=10; break;
    case 2: s=20; break;
    default: s=30;
  }
  return a+b+c+d+s;	//14+1+48+4+10
}
