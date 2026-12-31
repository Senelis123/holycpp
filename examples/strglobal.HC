// A `U8 *` global holds the address of its text, not the text. Writing the bytes into
// the pointer's own eight-byte slot left it pointing at nothing, and a string longer
// than eight characters was refused with "the text is longer than the object" - which
// is how this was found: the count of files that compile went up by four when the
// slot got the address instead.
U8 *s="abcdefghijklmnopqrstuvwxyzabcdefghijklmnop";
I64 main()
{
  I64 n=0;
  while (s[n])
    n++;
  return n;
}
