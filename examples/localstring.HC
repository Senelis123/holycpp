// `U8 s[]="hi there";` is as long as its text. The unsized array was given one word
// of frame, so the terminator went past the slot - to `[rbp0]`, which the assembler
// read as a symbol and the linker could not find.
I64 main()
{
  U8 s[]="hi there";
  I64 n=0;
  while (s[n])
    n++;
  return n*5+2;
}
