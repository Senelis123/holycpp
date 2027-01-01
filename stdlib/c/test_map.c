/* The C twin of tests/test_map.HC: a map that does not hash at all - two arrays and a
   linear scan. It answers the same questions by brute force, so if the hash table puts
   a key in the wrong slot the two runs stop agreeing. */
#include <stdio.h>
#include <stdlib.h>

typedef struct { long *keys; long *vals; unsigned char *used; long cap; long len; } Map;

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static int map_init(Map *m, long want)
{
  m->cap = want < 8 ? 8 : want;
  m->keys = calloc((size_t)m->cap, sizeof(long));
  m->vals = calloc((size_t)m->cap, sizeof(long));
  m->used = calloc((size_t)m->cap, 1);
  m->len = 0;
  return m->keys && m->vals && m->used;
}

static long map_find(Map *m, long k)
{
  long i;
  for (i = 0; i < m->cap; i++) if (m->used[i] && m->keys[i] == k) return i;
  return -1;
}

static long map_put(Map *m, long k, long v)
{
  long at = map_find(m, k);
  if (at >= 0) { m->vals[at] = v; return 0; }
  for (at = 0; at < m->cap; at++) {
    if (!m->used[at]) {
      m->keys[at] = k; m->vals[at] = v; m->used[at] = 1; m->len++;
      return 1;
    }
  }
  return -1;
}

static long map_get(Map *m, long k, long *out)
{
  long at = map_find(m, k);
  if (at < 0) return 0;
  *out = m->vals[at];
  return 1;
}

static long map_has(Map *m, long k) { return map_find(m, k) >= 0; }

static long map_del(Map *m, long k)
{
  long at = map_find(m, k);
  if (at < 0) return 0;
  m->used[at] = 0;
  m->len--;
  return 1;
}

static long map_value_sum(Map *m)
{
  long i, s = 0;
  for (i = 0; i < m->cap; i++) if (m->used[i]) s += m->vals[i];
  return s;
}

static void map_clear(Map *m)
{
  long i;
  for (i = 0; i < m->cap; i++) m->used[i] = 0;
  m->len = 0;
}

int main(void)
{
  Map m;
  long i, out, inserted, replaced, hits, misses, deletes;

  map_init(&m, 4096);
  printf("cap_covers %ld\n", m.cap >= m.len + 1);
  inserted = 0;
  for (i = 0; i < 500; i++) if (map_put(&m, i * 7, i * 3) == 1) inserted++;
  printf("inserted %ld\n", inserted);
  printf("len %ld\n", m.len);
  printf("cap_covers2 %ld\n", m.cap >= m.len + 1);
  printf("value_sum %ld\n", map_value_sum(&m));
  replaced = 0;
  for (i = 0; i < 500; i = i + 3) if (map_put(&m, i * 7, 100000 + i) == 0) replaced++;
  printf("replaced %ld\n", replaced);
  printf("len2 %ld\n", m.len);
  printf("value_sum2 %ld\n", map_value_sum(&m));
  hits = 0;
  for (i = 0; i < 500; i = i + 2) {
    out = -1;
    if (map_get(&m, i * 7, &out)) hits += out;
  }
  printf("hits %ld\n", hits);
  misses = 0;
  for (i = 0; i < 500; i++) if (!map_has(&m, 1000000 + i)) misses++;
  printf("misses %ld\n", misses);
  deletes = 0;
  for (i = 0; i < 500; i = i + 5) if (map_del(&m, i * 7)) deletes++;
  printf("deletes %ld\n", deletes);
  printf("len3 %ld\n", m.len);
  printf("value_sum3 %ld\n", map_value_sum(&m));
  printf("del_again %ld\n", map_del(&m, 0));
  printf("has_deleted %ld\n", map_has(&m, 35));
  printf("has_kept %ld\n", map_has(&m, 14));
  out = 0;
  printf("get_kept_ok %ld\n", map_get(&m, 14, &out));
  printf("get_kept %ld\n", out);
  printf("value_sum4 %ld\n", map_value_sum(&m));
  map_clear(&m);
  printf("len_clear %ld\n", m.len);
  printf("value_sum_clear %ld\n", map_value_sum(&m));
  check(m.len == 0, 1);
  return fails ? 1 : 42;
}
