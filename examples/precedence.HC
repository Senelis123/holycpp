// C precedence as the standard writes it: `*` before `+`, `&` before `^` before `|`,
// `<<` after `+`, `!=` above all the bit operators, and `/` grouping left to right.
I64 main()
{
  I64 a=2,b=3,c=4;
  if(a+b*c!=14) return 1;
  if((a+b)*c!=20) return 2;
  if((a|b&c)!=2) return 3;
  if(((a|b)&c)!=0) return 4;
  if((a^b&c)!=2) return 5;
  if(((a^b)&c)!=0) return 6;
  if(1<<2+1!=8) return 7;
  if((1<<2)+1!=5) return 8;
  if(16>>a+1!=2) return 9;
  I64 sh=3;
  if(1<<sh!=8) return 10;
  if(-a*3!=-6) return 11;
  if(a-b-c!=-5) return 12;
  if(a==2&&b==3||c==9) {} else return 13;
  if(!0!=1) return 14;
  if(~0!=-1) return 15;
  if(5%-3!=2) return 16;
  U64 u=0;
  if(u-1!=0xFFFFFFFFFFFFFFFF) return 17;
  if(a*b/c!=1) return 18;
  if(a/b*c!=0) return 19;
  return 42;
}
