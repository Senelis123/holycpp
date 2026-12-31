class Node
{
  I64 v;
  Node *next;
};

class List
{
  Node *head;
  Node *tail;
};

U0 Init(List *l)
{
  l->head=NULL;
  l->tail=NULL;
}

U0 Add(List *l, Node *n)
{
  n->next=NULL;
  if (l->tail)
    l->tail->next=n;
  else
    l->head=n;
  l->tail=n;
}

I64 Count(List *l)
{
  I64 n;
  Node *p;
  n=0;
  p=l->head;
  while (p) {
    n++;
    p=p->next;
  }
  return n;
}

I64 Main()
{
  List l;
  Node a, b, c;
  a.v=1;
  b.v=2;
  c.v=3;
  Init(&l);
  Add(&l,&a);
  Add(&l,&b);
  Add(&l,&c);
  return Count(&l)+l.head->v+l.tail->v;
}
