// A string into a `U8` array is bytes, not the address of the text. `U8 s[4]="abc";`
// stored the pointer and left the array uninitialised, so `s[i]` read a byte of the
// pointer instead of the letter. The same program built with gcc exits 99.
I64 main()
{
  U8 s[4]="abc";
  I64 i=2;
  return s[i];
}
