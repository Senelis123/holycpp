// The arena: alignment, zeroing, the failure that does not write, and the peak.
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
  U8 *a, *b, *c, *big;
  I64 i, zeros, distinct, mark;
  Scratch sc;
  MemInit();
  "used0 %d\n", MemUsed();
  a = MemAlloc(1);
  "used1 %d\n", MemUsed();
  b = MemAlloc(3);
  "used2 %d\n", MemUsed();
  c = MemAlloc(8);
  "used3 %d\n", MemUsed();
  Check(a != NULL, 1);
  Check(b != NULL, 2);
  Check(c != NULL, 3);
  Check(((I64)a) % 8 == 0, 4);
  Check(((I64)b) % 8 == 0, 5);
  Check(((I64)c) % 8 == 0, 6);
  a[0] = 5;
  b[0] = 6;
  b[2] = 7;
  c[7] = 8;
  zeros = 0;
  for (i = 0; i < 8; i++)
    if (c[i] == 0)
      zeros++;
  "zeros_c %d\n", zeros;
  distinct = 0;
  if (a != b && b != c && a != c)
    distinct = 1;
  "distinct %d\n", distinct;
  Check(b - a >= 1, 7);
  Check(c - b >= 3, 8);
  big = MemAlloc(HC_MEM_POOL);
  "big_null %d\n", big == NULL;
  "failures %d\n", MemFailures();
  Check(big == NULL, 9);
  Check(MemFailures() == 1, 10);
  "peak %d\n", MemPeak();
  "left %d\n", MemLeft();
  MemInit();
  "used_reset %d\n", MemUsed();
  "peak_reset %d\n", MemPeak();
  "failures_reset %d\n", MemFailures();
  mark = MemMark();
  "mark %d\n", mark;
  a = MemAlloc(100);
  "used_after_mark_alloc %d\n", MemUsed();
  MemRelease(mark);
  "used_after_release %d\n", MemUsed();
  b = MemAlloc(1);
  "reuse %d\n", b == a;
  MemRelease(-5);
  "release_negative %d\n", MemUsed();
  Check(MemUsed() == 0, 11);
  ScratchBegin(&sc);
  a = MemAlloc(50);
  "used_in_scratch %d\n", MemUsed();
  ScratchEnd(&sc);
  "used_after_scratch %d\n", MemUsed();
  Check(MemUsed() == 0, 12);
  big = MemAllocHost(1048576);
  "host_big %d\n", big != NULL;
  big[1048575] = 9;
  "host_last %d\n", big[1048575];
  MemFreeHost(big);
  "host_null %d\n", MemAllocHost(0) == NULL;
  Check(big != NULL, 13);
  big = MemAllocHostZeroed(64);
  big[63] = 5;
  zeros = 0;
  for (i = 0; i < 63; i++)
    if (big[i] == 0)
      zeros++;
  "host_zeros %d\n", zeros;
  "host_zeroed_last %d\n", big[63];
  MemFreeHost(big);
  Check(zeros == 63, 14);
  if (fails)
    return 1;
  return 42;
}
