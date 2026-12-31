// A table of text is rows of bytes: `U8 names[2][8]={"abc","de"}` locally and globally,
// and a class whose first field is the text, one class a row. Folding a string as a
// value refused the whole initialiser, so a table of text could not be written at all -
// and TempleOS writes its name tables exactly this way.
class Row
{
  U8 n[4];
};

U8 Names[2][4]={"ab","cd"};
Row Rows[2]={{"ef"},{"gh"}};

I64 main()
{
  U8 local[2][8]={"abc","de"};
  I64 n=0;
  if (Names[1][0]=='c')
    n+=14;
  if (Rows[1].n[0]=='g')
    n+=14;
  if (local[1][0]=='d')
    n+=14;
  return n;
}
