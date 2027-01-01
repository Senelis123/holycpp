// An array of pointers, the way a parser collects children: records are allocated, their
// addresses go into the array, and every answer comes back through a pointer.
#include "../std.HC"

I64 fails;

U0 Check(I64 ok, I64 id)
{
  if (!ok) {
    fails = fails + 1;
    "FAIL %d\n", id;
  }
}

class Item
{
  I64 id;
  I64 value;
};

PVec kids;
Item *items[64];

I64 Main()
{
  Item *p;
  Item *back;
  I64 i, sum, popped;
  MemInit();
  PVecInit(&kids, 4);
  for (i = 0; i < 50; i++) {
    items[i] = (Item *)MemAlloc(sizeof(Item));
    if (items[i] == NULL)
      return 1;
    items[i]->id = i;
    items[i]->value = i * 3;
    if (PVecPush(&kids, (U8 *)items[i]) != i + 1)
      return 2;
  }
  "len %d\n", PVecLen(&kids);
  "cap %d\n", PVecCap(&kids);
  sum = 0;
  for (i = 0; i < PVecLen(&kids); i++) {
    p = (Item *)PVecGet(&kids, i);
    sum = sum + p->value;
  }
  "sum %d\n", sum;
  back = (Item *)PVecGet(&kids, 0);
  "first %d %d\n", back->id, back->value;
  back = (Item *)PVecGet(&kids, 49);
  "last %d %d\n", back->id, back->value;
  "oob %d\n", PVecIn(&kids, 50);
  "oob_ptr %d\n", PVecGet(&kids, 50) == NULL;
  p = (Item *)MemAlloc(sizeof(Item));
  p->id = 99;
  p->value = 1000;
  "set %d\n", PVecSet(&kids, 10, (U8 *)p);
  back = (Item *)PVecGet(&kids, 10);
  "at10 %d %d\n", back->id, back->value;
  popped = 0;
  for (i = 0; i < 3; i++) {
    p = (Item *)PVecPop(&kids);
    if (p)
      popped = popped + p->value;
  }
  "popped %d\n", popped;
  "len2 %d\n", PVecLen(&kids);
  "last2 %d\n", ((Item *)PVecGet(&kids, PVecLen(&kids) - 1))->id;
  PVecClear(&kids);
  "len3 %d\n", PVecLen(&kids);
  "cap3 %d\n", PVecCap(&kids);
  Check(PVecLen(&kids) == 0, 1);
  PVecFree(&kids);
  Check(MemUsed() == 0, 2);
  if (fails)
    return 1;
  return 42;
}
