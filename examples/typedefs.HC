// A typedef name stands for a type: a variable of a typedef'd class has that
// class's fields, and `sizeof` of a typedef is the size of what it names.
class P { I64 x,y; };
typedef P P2;
typedef I64 MyInt;
typedef U8 *Str;
I64 main()
{
  P2 p;
  MyInt v;
  Str s="AB";
  p.x=40;
  p.y=2;
  v=sizeof(P2);
  if(v!=16) return 1;
  if(sizeof(MyInt)!=8) return 2;
  if(sizeof(Str)!=8) return 3;
  return p.x+p.y+s[0]-65;
}
