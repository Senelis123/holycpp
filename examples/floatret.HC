// A float returned where the function promises an integer is converted, not
// reinterpreted; a wide local initialiser goes through a register because x86
// takes at most a 32-bit immediate into memory; and `*p++` reads the pointee's
// width, not a whole word.
F64 a[3]={1.5,2.5,38.0};
I64 int_of(F64 v){ return v; }
I64 main()
{
  F64 s=0;
  I64 i;
  for(i=0;i<3;i++) s=s+a[i];
  if(int_of(s)!=42) return 1;
  U8 text[4]="abc";
  U8 *p=text;
  I64 n=0;
  while(*p++) n++;
  if(n!=3) return 2;
  F64 local[2]={1.5,40.5};
  if(local[0]+local[1]!=42.0) return 3;
  return 42;
}
