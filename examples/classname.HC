// A variable may share a class's name. `I64 C;` declares the variable while `C`
// still names the class, and `C=2;` assigns to the variable: read as a
// declaration of type C it was a parse error, which refused a valid statement.
class C
{
  I64 v;
};
I64 main()
{
  I64 C;
  C=2;
  if(C!=2) return 1;
  C c;
  c.v=40;
  return c.v+C;
}
