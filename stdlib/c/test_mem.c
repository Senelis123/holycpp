/* The C twin of tests/test_mem.HC: the same documented arena rule - align to 8, bump,
   zero, refuse what does not fit - written over a malloc'd block, and the same lines
   printed. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

#define POOL 262144

static unsigned char *pool;
static long used, peak, failed;

static void mem_init(void) { used = 0; peak = 0; failed = 0; }

static unsigned char *mem_alloc(long bytes)
{
  long start;
  unsigned char *p;
  if (bytes < 0) { failed++; return NULL; }
  start = used;
  if (start % 8) start += 8 - start % 8;
  if (start + bytes > POOL) { failed++; return NULL; }
  used = start + bytes;
  if (used > peak) peak = used;
  p = pool + start;
  memset(p, 0, (size_t)bytes);
  return p;
}

static long mem_mark(void) { return used; }

static void mem_release(long mark)
{
  if (mark < 0) mark = 0;
  if (mark > used) mark = used;
  used = mark;
}

static unsigned char *mem_alloc_host_zeroed(long bytes)
{
  unsigned char *p;
  if (bytes < 1) return NULL;
  p = calloc((size_t)bytes, 1);
  return p;
}

static unsigned char *mem_alloc_host(long bytes)
{
  if (bytes < 1) return NULL;
  return malloc((size_t)bytes);
}

static int fails;
static void check(long ok, long id)
{
  if (!ok) { fails++; printf("FAIL %ld\n", id); }
}

int main(void)
{
  unsigned char *a, *b, *c, *big;
  long i, zeros, distinct, mark;

  pool = malloc(POOL);
  mem_init();
  printf("used0 %ld\n", used);
  a = mem_alloc(1);
  printf("used1 %ld\n", used);
  b = mem_alloc(3);
  printf("used2 %ld\n", used);
  c = mem_alloc(8);
  printf("used3 %ld\n", used);
  check(a != NULL, 1);
  check(b != NULL, 2);
  check(c != NULL, 3);
  check(((long)(uintptr_t)a) % 8 == 0, 4);
  check(((long)(uintptr_t)b) % 8 == 0, 5);
  check(((long)(uintptr_t)c) % 8 == 0, 6);
  a[0] = 5;
  b[0] = 6;
  b[2] = 7;
  c[7] = 8;
  zeros = 0;
  for (i = 0; i < 8; i++)
    if (c[i] == 0) zeros++;
  printf("zeros_c %ld\n", zeros);
  distinct = 0;
  if (a != b && b != c && a != c) distinct = 1;
  printf("distinct %ld\n", distinct);
  check(b - a >= 1, 7);
  check(c - b >= 3, 8);
  big = mem_alloc(POOL);
  printf("big_null %ld\n", big == NULL);
  printf("failures %ld\n", failed);
  check(big == NULL, 9);
  check(failed == 1, 10);
  printf("peak %ld\n", peak);
  printf("left %ld\n", POOL - used);
  mem_init();
  printf("used_reset %ld\n", used);
  printf("peak_reset %ld\n", peak);
  printf("failures_reset %ld\n", failed);
  mark = mem_mark();
  printf("mark %ld\n", mark);
  a = mem_alloc(100);
  printf("used_after_mark_alloc %ld\n", used);
  mem_release(mark);
  printf("used_after_release %ld\n", used);
  b = mem_alloc(1);
  printf("reuse %ld\n", b == a);
  mem_release(-5);
  printf("release_negative %ld\n", used);
  check(used == 0, 11);
  mark = mem_mark();
  a = mem_alloc(50);
  printf("used_in_scratch %ld\n", used);
  mem_release(mark);
  printf("used_after_scratch %ld\n", used);
  check(used == 0, 12);
  big = mem_alloc_host(1048576);
  printf("host_big %ld\n", big != NULL);
  big[1048575] = 9;
  printf("host_last %d\n", big[1048575]);
  free(big);
  printf("host_null %ld\n", mem_alloc_host(0) == NULL);
  check(big != NULL, 13);
  big = mem_alloc_host_zeroed(64);
  big[63] = 5;
  zeros = 0;
  for (i = 0; i < 63; i++) if (big[i] == 0) zeros++;
  printf("host_zeros %ld\n", zeros);
  printf("host_zeroed_last %d\n", big[63]);
  free(big);
  check(zeros == 63, 14);
  free(pool);
  return fails ? 1 : 42;
}
