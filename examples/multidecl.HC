// Two pointers declared on one line, the way `Demo/Games/MassSpring.HC` writes
// `MyMass *tmpm1,*tmpm2;`.
class Node
{
  I64 value;
  Node *next;
};

I64 Main()
{
  Node a, b;
  Node *first, *second;
  a.value=5;
  b.value=7;
  a.next=&b;
  b.next=NULL;
  first=&a;
  second=first->next;
  return first->value+second->value;
}
