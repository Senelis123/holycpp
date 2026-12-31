// A name the assembler reads as its own word. A function called `Eq` produced
// `invalid use of operator "Eq"` and the file never assembled, the same way a global
// called `dx` looked like a register. Such a name is emitted with an `hc_` prefix, at
// its definition and at every use, so the link is unaffected. The same program built
// with gcc exits 42.
I64 Eq(U8 *a,U8 *b)
{
  while(*a && *a==*b) {
    a++;
    b++;
  }
  return *a-*b;
}

I64 main()
{
  return Eq("abc","abc")==0 ? 42 : 0;
}
