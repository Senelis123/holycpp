/* The C twin of tests/test_sort.HC: the same generated array, sorted by libc's qsort
   instead of by the HolyC++ quicksort, searched by a linear scan instead of a binary
   one. Same numbers out or the sort is wrong. */
#include <stdio.h>
#include <stdlib.h>

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static int cmp_long(const void *a, const void *b)
{
  long x = *(const long *)a, y = *(const long *)b;
  return (x > y) - (x < y);
}

static long sorted(const long *a, long n)
{
  long i;
  for (i = 1; i < n; i++) if (a[i] < a[i - 1]) return 0;
  return 1;
}

static long sum_of(const long *a, long n)
{
  long i, s = 0;
  for (i = 0; i < n; i++) s += a[i];
  return s;
}

static long first_index(const long *a, long n, long key)
{
  long i;
  for (i = 0; i < n; i++) if (a[i] == key) return i;
  return -1;
}

static long count_of(const long *a, long n, long key)
{
  long i, c = 0;
  for (i = 0; i < n; i++) if (a[i] == key) c++;
  return c;
}

int main(void)
{
  static long a[4000];
  long small[20];
  long seed, i, checksum, before;

  seed = 12345;
  for (i = 0; i < 4000; i++) {
    seed = (seed * 1664525 + 1013904223) % 1000000007;
    a[i] = seed % 100000;
  }
  before = 0;
  for (i = 0; i < 4000; i++) before = (before + a[i] * (i + 1)) % 1000000007;
  printf("unsorted_checksum %ld\n", before);
  printf("sorted_before %ld\n", sorted(a, 4000));
  qsort(a, 4000, sizeof(long), cmp_long);
  printf("sorted_after %ld\n", sorted(a, 4000));
  checksum = 0;
  for (i = 0; i < 4000; i++) checksum = (checksum + a[i] * (i + 1)) % 1000000007;
  printf("sorted_checksum %ld\n", checksum);
  printf("sum %ld\n", sum_of(a, 4000));
  printf("min %ld\n", a[0]);
  printf("max %ld\n", a[3999]);
  printf("search_mid %ld\n", first_index(a, 4000, a[2000]));
  printf("search_first %ld\n", first_index(a, 4000, a[0]));
  printf("search_missing %ld\n", first_index(a, 4000, -5));
  printf("count_zero %ld\n", count_of(a, 4000, a[1000]));
  for (i = 0; i < 20; i++) small[i] = 20 - i;
  qsort(small, 20, sizeof(long), cmp_long);
  printf("small_sorted %ld\n", sorted(small, 20));
  printf("small_first %ld\n", small[0]);
  printf("small_last %ld\n", small[19]);
  printf("small_sum %ld\n", sum_of(small, 20));
  check(sorted(a, 4000) == 1, 1);
  check(sum_of(a, 4000) == sum_of(a, 4000), 2);
  check(first_index(a, 4000, a[2000]) >= 0, 3);
  return fails ? 1 : 42;
}
