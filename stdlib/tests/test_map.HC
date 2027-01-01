// A hash map: five hundred keys in, the length and a value checksum out, then
// replacements, deletes and the growth that rehashes. A C twin that answers the same
// lines with a linear scan is the oracle: the hash decides where a key sits, the
// linear scan does not, and both have to agree on what the map holds.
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
  Map m;
  I64 i, out, inserted, replaced, hits, misses, deletes;
  MemInit();
  MapInit(&m, 8);
  "cap_covers %d\n", MapCap(&m) >= MapLen(&m) + 1;
  inserted = 0;
  for (i = 0; i < 500; i++)
    if (MapPut(&m, i * 7, i * 3) == 1)
      inserted++;
  "inserted %d\n", inserted;
  "len %d\n", MapLen(&m);
  "cap_covers2 %d\n", MapCap(&m) >= MapLen(&m) + 1;
  "value_sum %d\n", MapValueSum(&m);
  replaced = 0;
  for (i = 0; i < 500; i = i + 3)
    if (MapPut(&m, i * 7, 100000 + i) == 0)
      replaced++;
  "replaced %d\n", replaced;
  "len2 %d\n", MapLen(&m);
  "value_sum2 %d\n", MapValueSum(&m);
  hits = 0;
  for (i = 0; i < 500; i = i + 2) {
    out = -1;
    if (MapGet(&m, i * 7, &out))
      hits = hits + out;
  }
  "hits %d\n", hits;
  misses = 0;
  for (i = 0; i < 500; i++)
    if (!MapHas(&m, 1000000 + i))
      misses++;
  "misses %d\n", misses;
  deletes = 0;
  for (i = 0; i < 500; i = i + 5)
    if (MapDel(&m, i * 7))
      deletes++;
  "deletes %d\n", deletes;
  "len3 %d\n", MapLen(&m);
  "value_sum3 %d\n", MapValueSum(&m);
  "del_again %d\n", MapDel(&m, 0);
  "has_deleted %d\n", MapHas(&m, 35);
  "has_kept %d\n", MapHas(&m, 14);
  out = 0;
  "get_kept_ok %d\n", MapGet(&m, 14, &out);
  "get_kept %d\n", out;
  "value_sum4 %d\n", MapValueSum(&m);
  MapClear(&m);
  "len_clear %d\n", MapLen(&m);
  "value_sum_clear %d\n", MapValueSum(&m);
  Check(MapLen(&m) == 0, 1);
  if (fails)
    return 1;
  return 42;
}
