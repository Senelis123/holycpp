// The stdlib's list as a queue, and its sort on the way out: push forty values, drain
// them in order, sort what came out, and answer with a checksum of the sorted run.
// This is the shape TempleOS code uses a linked list for - a work queue that is
// filled on one side and emptied on the other.
#include "../stdlib/std.HC"

I64 Main()
{
  List q;
  I64 buf[64];
  I64 i, n, out, checksum, seed;
  MemInit();
  ListInit(&q);
  seed = 7;
  for (i = 0; i < 40; i++) {
    seed = (seed * 1664525 + 1013904223) % 1000000007;
    if (ListPush(&q, seed % 1000) < 0)
      return 1;
  }
  n = 0;
  while (ListPopFront(&q, &out)) {
    buf[n] = out;
    n++;
  }
  if (n != 40 || ListLen(&q) != 0)
    return 2;
  Sort(buf, n);
  if (!SortSorted(buf, n))
    return 3;
  checksum = 0;
  for (i = 0; i < n; i++)
    checksum = (checksum + buf[i] * (i + 1)) % 251;
  "drained %d min %d max %d\n", n, buf[0], buf[n - 1];
  return checksum;
}
