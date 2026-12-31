// Values at file scope. A global array with an initialiser list used to fall through to
// `.zero`, so `I64 g[4]=1,2,3,4;` read back as four zeros. Each literal is now written
// out, a byte array takes its own width, and a two-dimension array takes a flat list in
// row-major order.
I64 x=7;
U8 flags[3]=1,0,1;
I64 m[2][2]=1,2,3,4;

I64 main()
{
  return x*100+flags[0]*10+flags[2]+m[1][1];
}
