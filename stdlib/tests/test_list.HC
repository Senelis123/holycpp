// A linked list and the queue it makes: append, prepend, pop from both ends, index,
// reverse. Nodes come from the arena, so the whole test also proves that allocating
// a hundred small records in a row works.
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
  List l;
  I64 i, out, sum;
  MemInit();
  ListInit(&l);
  for (i = 0; i < 100; i++)
    ListPush(&l, i);
  "len %d\n", ListLen(&l);
  "sum %d\n", ListSum(&l);
  "first %d\n", ListAt(&l, 0);
  "last %d\n", ListAt(&l, 99);
  "at50 %d\n", ListAt(&l, 50);
  "oob %d\n", ListIn(&l, 100);
  "oob_value %d\n", ListAt(&l, 100);
  "idx %d\n", ListIndexOf(&l, 42);
  "idx_missing %d\n", ListIndexOf(&l, 4242);
  for (i = 0; i < 10; i++)
    ListPushFront(&l, 1000 + i);
  "len2 %d\n", ListLen(&l);
  "first2 %d\n", ListAt(&l, 0);
  sum = 0;
  for (i = 0; i < 10; i++)
    if (ListPopFront(&l, &out))
      sum = sum + out;
  "popped_front %d\n", sum;
  "len3 %d\n", ListLen(&l);
  "first3 %d\n", ListAt(&l, 0);
  sum = 0;
  for (i = 0; i < 5; i++)
    if (ListPopBack(&l, &out))
      sum = sum + out;
  "popped_back %d\n", sum;
  "len4 %d\n", ListLen(&l);
  "last4 %d\n", ListAt(&l, ListLen(&l) - 1);
  "sum4 %d\n", ListSum(&l);
  ListReverse(&l);
  "rev_first %d\n", ListAt(&l, 0);
  "rev_last %d\n", ListAt(&l, ListLen(&l) - 1);
  "rev_sum %d\n", ListSum(&l);
  "rev_len %d\n", ListLen(&l);
  "empty_pop %d\n", ListPopFront(&l, &out);
  ListClear(&l);
  "len_clear %d\n", ListLen(&l);
  Check(ListLen(&l) == 0, 1);
  if (fails)
    return 1;
  return 42;
}
