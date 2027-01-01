// A global class instance whose first field is a byte array takes its text the
// way a table of rows does: `N gn={"abc",5};` writes the bytes and the
// terminator into the field, not the address of the string.
class N
{
  U8 name[8];
  I64 v;
};
N gn={"abc",5};
I64 main()
{
  if(gn.name[0]!='a') return 1;
  if(gn.name[2]!='c') return 2;
  if(gn.name[3]!=0) return 3;
  if(gn.v!=5) return 4;
  return 42;
}
