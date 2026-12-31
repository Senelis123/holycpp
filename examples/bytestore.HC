I64 Main()
{
  U8 buf[8];
  U8 *p;
  p=buf;
  p[0]=200;
  p[1]=30;
  return buf[0]+buf[1];
}
