// The string map, used the way a compiler would: count words in a line, then read the
// counts back by name. Keys are copied on the way in, so the buffer the words come from
// can be overwritten between inserts.
#include "../std.HC"

I64 fails;

U0 Check(I64 ok, I64 id)
{
  if (!ok) {
    fails = fails + 1;
    "FAIL %d\n", id;
  }
}

U8 text[128];
U8 word[32];
SMap counts;

I64 Main()
{
  I64 at, end, i, n, sum, out, distinct, keybytes;
  MemInit();
  if (!SMapInit(&counts, 4))
    return 1;
  StrCopy(text, "the quick brown fox jumps over the lazy dog the fox", 128);
  at = 0;
  sum = 0;
  while (text[at]) {
    while (text[at] == ' ')
      at++;
    if (!text[at])
      break;
    end = StrChr(&text[at], ' ');
    if (end < 0)
      end = StrLen(&text[at]);
    for (i = 0; i < end && i < 31; i++)
      word[i] = text[at + i];
    word[i] = 0;
    out = 0;
    if (SMapGet(&counts, word, &out))
      SMapPut(&counts, word, out + 1);
    else
      SMapPut(&counts, word, 1);
    sum++;
    at = at + end;
  }
  "words %d\n", sum;
  "distinct %d\n", SMapLen(&counts);
  "value_sum %d\n", SMapValueSum(&counts);
  "key_bytes %d\n", SMapKeyBytes(&counts);
  "the %d\n", SMapGet(&counts, "the", &out);
  "the_value %d\n", out;
  "fox_value %d\n", SMapGet(&counts, "fox", &out);
  "fox_count %d\n", out;
  "dog_count %d\n", SMapGet(&counts, "dog", &out);
  "dog_value %d\n", out;
  "absent %d\n", SMapHas(&counts, "cat");
  "present %d\n", SMapHas(&counts, "lazy");
  "del %d\n", SMapDel(&counts, "the");
  "del_again %d\n", SMapDel(&counts, "the");
  "len_after_del %d\n", SMapLen(&counts);
  "sum_after_del %d\n", SMapValueSum(&counts);
  "has_deleted %d\n", SMapHas(&counts, "the");
  "empty_key %d\n", SMapHas(&counts, "");
  distinct = SMapLen(&counts);
  keybytes = SMapKeyBytes(&counts);
  "recheck %d %d\n", distinct, keybytes;
  Check(distinct == 7, 1);
  Check(SMapValueSum(&counts) == 8, 2);
  if (fails)
    return 1;
  return 42;
}
