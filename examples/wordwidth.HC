// A value narrower than a word is cut to its own width everywhere it lives: a U16
// field, a U16 global, a signed I16 global, and a function that promises a U8. The
// field and the global wrapped past 65535 instead of to zero, the signed global read
// back as a large positive number, and `U8 Narrow(){return -1;}` left -1 in rax so the
// caller compared it against 255 and answered no.
U16 Gu=65535;
I16 Gi=-5;

class S
{
  U16 h;
  U8 b;
};

U8 Narrow()
{
  return -1;
}

I64 main()
{
  S s;
  s.h=65535;
  s.h+=1;
  Gu+=1;
  I64 n=0;
  if (s.h==0)
    n+=20;
  if (Gu==0)
    n+=20;
  if (Narrow()==255)
    n+=2;
  if (!(Gi<0))
    n=0;
  return n;
}
