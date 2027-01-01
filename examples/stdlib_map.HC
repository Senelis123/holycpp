// The stdlib's hash map, used the way a program uses one: five hundred keys in, every
// one read back, and the sum of the values returned as the answer. The expected exit
// code was worked out independently (sum of k*k for k<500, mod 251), so the program
// has to arrive at it on its own.
#include "../stdlib/std.HC"

I64 Main()
{
  Map m;
  I64 k, out, sum, hits;
  MemInit();
  if (!MapInit(&m, 8))
    return 1;
  for (k = 0; k < 500; k++)
    if (MapPut(&m, k, k * k) < 0)
      return 2;
  if (MapLen(&m) != 500)
    return 3;
  hits = 0;
  for (k = 0; k < 500; k++) {
    out = -1;
    if (!MapGet(&m, k, &out))
      return 4;
    if (out != k * k)
      return 5;
    hits++;
  }
  sum = MapValueSum(&m);
  "keys %d hits %d sum %d\n", MapLen(&m), hits, sum;
  return sum % 251;
}
