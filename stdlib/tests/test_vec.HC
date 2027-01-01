// A vector that grows past its first capacity, then gives its bytes back by
// MemInit: the length, the capacity it settled on, and a checksum of the contents.
#include "../std.HC"

I64 fails;

U0 Check(I64 ok, I64 id)
{
  if (!ok) {
    fails = fails + 1;
    "FAIL %d\n", id;
  }
}

I64 Main()
{
  Vec v;
  I64 i, sum, weighted, pops;
  MemInit();
  VecInit(&v, 4);
  "cap0 %d\n", VecCap(&v);
  for (i = 0; i < 1000; i++)
    VecPush(&v, i % 97);
  "len %d\n", VecLen(&v);
  "cap %d\n", VecCap(&v);
  "sum %d\n", VecSum(&v);
  weighted = 0;
  for (i = 0; i < VecLen(&v); i++)
    weighted = (weighted + VecGet(&v, i) * (i + 1)) % 1000000007;
  "weighted %d\n", weighted;
  "first %d\n", VecGet(&v, 0);
  "last %d\n", VecGet(&v, 999);
  "at500 %d\n", VecGet(&v, 500);
  "oob %d\n", VecIn(&v, 1000);
  "oob_value %d\n", VecGet(&v, 1000);
  "oob_set %d\n", VecSet(&v, 1000, 5);
  "set %d\n", VecSet(&v, 500, 1000);
  "at500b %d\n", VecGet(&v, 500);
  "sum2 %d\n", VecSum(&v);
  "idx %d\n", VecIndexOf(&v, 1000);
  "idx_missing %d\n", VecIndexOf(&v, 12345);
  pops = 0;
  for (i = 0; i < 5; i++)
    pops = pops + VecPop(&v);
  "pops %d\n", pops;
  "len2 %d\n", VecLen(&v);
  VecClear(&v);
  "len3 %d\n", VecLen(&v);
  "cap3 %d\n", VecCap(&v);
  "push_after_clear %d\n", VecPush(&v, 7);
  "sum3 %d\n", VecSum(&v);
  Check(VecLen(&v) == 1, 1);
  Check(VecGet(&v, 0) == 7, 2);
  Check(VecCap(&v) == 1024, 3);
  VecFree(&v);
  "len_free %d\n", VecLen(&v);
  "cap_free %d\n", VecCap(&v);
  Check(MemUsed() == 0, 4);
  if (fails)
    return 1;
  return 42;
}
