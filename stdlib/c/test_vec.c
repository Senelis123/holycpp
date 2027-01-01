/* The C twin of tests/test_vec.HC: the same vector built on realloc, with the same
   doubling rule, printing the same lines. */
#include <stdio.h>
#include <stdlib.h>

typedef struct { long *data; long len; long cap; } Vec;

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static void vec_init(Vec *v, long cap)
{
  if (cap < 4) cap = 4;
  v->data = malloc((size_t)cap * sizeof(long));
  v->len = 0;
  v->cap = cap;
}

static int vec_reserve(Vec *v, long need)
{
  long cap;
  if (need <= v->cap) return 1;
  cap = v->cap < 4 ? 4 : v->cap;
  while (cap < need) cap *= 2;
  v->data = realloc(v->data, (size_t)cap * sizeof(long));
  v->cap = cap;
  return v->data != NULL;
}

static long vec_push(Vec *v, long x)
{
  if (!vec_reserve(v, v->len + 1)) return -1;
  v->data[v->len++] = x;
  return v->len;
}

static long vec_get(Vec *v, long i) { return (i < 0 || i >= v->len) ? 0 : v->data[i]; }
static long vec_in(Vec *v, long i) { return !(i < 0 || i >= v->len); }
static long vec_set(Vec *v, long i, long x)
{
  if (i < 0 || i >= v->len) return 0;
  v->data[i] = x;
  return 1;
}
static void vec_free(Vec *v)
{
  free(v->data);
  v->data = NULL;
  v->len = 0;
  v->cap = 0;
}

static long vec_pop(Vec *v) { return v->len < 1 ? 0 : v->data[--v->len]; }
static long vec_sum(Vec *v)
{
  long i, s = 0;
  for (i = 0; i < v->len; i++) s += v->data[i];
  return s;
}
static long vec_index_of(Vec *v, long x)
{
  long i;
  for (i = 0; i < v->len; i++) if (v->data[i] == x) return i;
  return -1;
}

int main(void)
{
  Vec v;
  long i, weighted, pops;

  vec_init(&v, 4);
  printf("cap0 %ld\n", v.cap);
  for (i = 0; i < 1000; i++) vec_push(&v, i % 97);
  printf("len %ld\n", v.len);
  printf("cap %ld\n", v.cap);
  printf("sum %ld\n", vec_sum(&v));
  weighted = 0;
  for (i = 0; i < v.len; i++) weighted = (weighted + vec_get(&v, i) * (i + 1)) % 1000000007;
  printf("weighted %ld\n", weighted);
  printf("first %ld\n", vec_get(&v, 0));
  printf("last %ld\n", vec_get(&v, 999));
  printf("at500 %ld\n", vec_get(&v, 500));
  printf("oob %ld\n", vec_in(&v, 1000));
  printf("oob_value %ld\n", vec_get(&v, 1000));
  printf("oob_set %ld\n", vec_set(&v, 1000, 5));
  printf("set %ld\n", vec_set(&v, 500, 1000));
  printf("at500b %ld\n", vec_get(&v, 500));
  printf("sum2 %ld\n", vec_sum(&v));
  printf("idx %ld\n", vec_index_of(&v, 1000));
  printf("idx_missing %ld\n", vec_index_of(&v, 12345));
  pops = 0;
  for (i = 0; i < 5; i++) pops += vec_pop(&v);
  printf("pops %ld\n", pops);
  printf("len2 %ld\n", v.len);
  v.len = 0;
  printf("len3 %ld\n", v.len);
  printf("cap3 %ld\n", v.cap);
  printf("push_after_clear %ld\n", vec_push(&v, 7));
  printf("sum3 %ld\n", vec_sum(&v));
  check(v.len == 1, 1);
  check(vec_get(&v, 0) == 7, 2);
  check(v.cap == 1024, 3);
  vec_free(&v);
  printf("len_free %ld\n", v.len);
  printf("cap_free %ld\n", v.cap);
  check(v.data == NULL, 4);
  return fails ? 1 : 42;
}
