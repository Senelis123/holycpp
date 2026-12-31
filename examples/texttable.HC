// A table of text is rows of bytes: `U8 names[2][8]={"abc","de"}` locally and globally,
// a class whose first field is the text with one class a row, and a row that holds text
// and numbers together. Folding a string as a value refused the whole initialiser, so a
// table of text could not be written at all - and TempleOS writes its name tables
// exactly this way.
class Row
{
  U8 n[4];
};

class Rec
{
  U8 n[4];
  I64 k;
};

U8 Names[2][4]={"ab","cd"};
Row Rows[2]={{"ef"},{"gh"}};
Rec Recs[2]={{"ij",1},{"kl",2}};

I64 main()
{
  U8 local[2][8]={"abc","de"};
  I64 n=0;
  if (Names[1][0]=='c')
    n+=10;
  if (Rows[1].n[0]=='g')
    n+=10;
  if (local[1][0]=='d')
    n+=10;
  if (Recs[1].n[0]=='k' && Recs[1].k==2)
    n+=12;
  return n;
}
