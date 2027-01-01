// A global pointer initialised to NULL holds zero. Thirteen files in the
// TempleOS mirror open with `CMathODE *ode=NULL;` and every one of them was
// refused over it.
class CMathODE
{
  I64 x;
};
CMathODE *ode=NULL;
I64 *gp=NULL;
U8 *text="hi";
I64 main()
{
  if(ode!=NULL) return 1;
  if(gp!=NULL) return 2;
  if(text[0]!='h') return 3;
  if(text[1]!='i') return 4;
  return 42;
}
