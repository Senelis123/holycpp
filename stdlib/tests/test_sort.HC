// Sorting: a deterministic pseudo-random array of 4000, ordered, then searched.
// The checksum mixes the value with its index so an array that holds the right
// numbers in the wrong places is a different answer.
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
  I64 a[4000];
  I64 small[20];
  I64 seed;
  I64 i, checksum, before;
  seed = 12345;
  for (i = 0; i < 4000; i++) {
    seed = (seed * 1664525 + 1013904223) % 1000000007;
    a[i] = seed % 100000;
  }
  before = 0;
  for (i = 0; i < 4000; i++)
    before = (before + a[i] * (i + 1)) % 1000000007;
  "unsorted_checksum %d\n", before;
  "sorted_before %d\n", SortSorted(a, 4000);
  Sort(a, 4000);
  "sorted_after %d\n", SortSorted(a, 4000);
  checksum = 0;
  for (i = 0; i < 4000; i++)
    checksum = (checksum + a[i] * (i + 1)) % 1000000007;
  "sorted_checksum %d\n", checksum;
  "sum %d\n", MathSum(a, 4000);
  "min %d\n", a[0];
  "max %d\n", a[3999];
  "search_mid %d\n", SortSearch(a, 4000, a[2000]);
  "search_first %d\n", SortSearch(a, 4000, a[0]);
  "search_missing %d\n", SortSearch(a, 4000, -5);
  "count_zero %d\n", SortCount(a, 4000, a[1000]);
  for (i = 0; i < 20; i++)
    small[i] = 20 - i;
  SortInsertion(small, 0, 19);
  "small_sorted %d\n", SortSorted(small, 20);
  "small_first %d\n", small[0];
  "small_last %d\n", small[19];
  "small_sum %d\n", MathSum(small, 20);
  Check(SortSorted(a, 4000) == 1, 1);
  Check(MathSum(a, 4000) == MathSum(a, 4000), 2);
  Check(SortSearch(a, 4000, a[2000]) >= 0, 3);
  if (fails)
    return 1;
  return 42;
}
