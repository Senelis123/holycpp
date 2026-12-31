class B
{
  U8 a;
  U16 b;
  U8 c;
};

I64 Main()
{
  B x;
  x.a=200;
  x.b=1000;
  x.c=50;
  return x.a+x.c+ (x.b&0xFF);
}
