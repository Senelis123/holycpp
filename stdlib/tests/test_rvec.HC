// A vector of records stored inline: the shape a parser keeps nodes in. Pushing copies
// the caller's struct, and the array grows by doubling, so a hundred nodes cost a handful
// of allocations instead of a hundred.
#include "../std.HC"

I64 fails;

U0 Check(I64 ok, I64 id)
{
  if (!ok) {
    fails = fails + 1;
    "FAIL %d\n", id;
  }
}

class Node
{
  I64 kind;
  I64 value;
};

RVec nodes;
Node n;

I64 Main()
{
  Node *back;
  I64 i, sum, kinds;
  MemInit();
  if (!RVecInit(&nodes, 4, sizeof(Node)))
    return 1;
  "esize %d\n", RVecSize(&nodes);
  for (i = 0; i < 100; i++) {
    n.kind = i % 3;
    n.value = i * i % 1000;
    if (RVecPush(&nodes, (U8 *)&n) != i + 1)
      return 2;
  }
  "len %d\n", RVecLen(&nodes);
  "cap %d\n", RVecCap(&nodes);
  sum = 0;
  for (i = 0; i < RVecLen(&nodes); i++) {
    back = (Node *)RVecGet(&nodes, i);
    sum = sum + back->value;
  }
  "sum %d\n", sum;
  back = (Node *)RVecGet(&nodes, 0);
  "first %d %d\n", back->kind, back->value;
  back = (Node *)RVecGet(&nodes, 99);
  "last %d %d\n", back->kind, back->value;
  "oob %d\n", RVecIn(&nodes, 100);
  "oob_ptr %d\n", RVecGet(&nodes, 100) == NULL;
  n.kind = 7;
  n.value = 12345;
  "set %d\n", RVecSet(&nodes, 50, (U8 *)&n);
  back = (Node *)RVecGet(&nodes, 50);
  "at50 %d %d\n", back->kind, back->value;
  kinds = 0;
  for (i = 0; i < RVecLen(&nodes); i++) {
    back = (Node *)RVecGet(&nodes, i);
    if (back->kind == 2)
      kinds++;
  }
  "kinds2 %d\n", kinds;
  RVecClear(&nodes);
  "len2 %d\n", RVecLen(&nodes);
  "cap2 %d\n", RVecCap(&nodes);
  RVecFree(&nodes);
  Check(MemUsed() == 0, 1);
  if (fails)
    return 1;
  return 42;
}
