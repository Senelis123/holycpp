class CPoint
{
  I64 x;
  I64 y;
};

I64 Sum(CPoint *p)
{
  return p->x+p->y;
}

I64 Main()
{
  CPoint a;
  CPoint *q;
  a.x=30;
  a.y=12;
  q=&a;
  q->x=q->x+1;
  return Sum(q);
}
