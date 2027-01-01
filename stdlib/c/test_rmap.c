/* The C twin of tests/test_rmap.HC: a symbol table that does not hash - a flat list of
   malloc'd records compared by key - so a record the hash table copies into the wrong
   slot, or truncates, shows up as a different line. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { long kind; long addr; char name[8]; } Sym;

typedef struct { long *keys; Sym **recs; unsigned char *used; long cap; long len; } RMap;

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static int rmap_init(RMap *m, long want)
{
  m->cap = want < 8 ? 8 : want;
  m->keys = calloc((size_t)m->cap, sizeof(long));
  m->recs = calloc((size_t)m->cap, sizeof(Sym *));
  m->used = calloc((size_t)m->cap, 1);
  m->len = 0;
  return m->keys && m->recs && m->used;
}

static long rmap_find(RMap *m, long k)
{
  long i;
  for (i = 0; i < m->cap; i++) if (m->used[i] && m->keys[i] == k) return i;
  return -1;
}

static long rmap_put(RMap *m, long k, const Sym *rec)
{
  long at = rmap_find(m, k);
  if (at >= 0) { memcpy(m->recs[at], rec, sizeof(Sym)); return 0; }
  for (at = 0; at < m->cap; at++) {
    if (!m->used[at]) {
      m->recs[at] = malloc(sizeof(Sym));
      memcpy(m->recs[at], rec, sizeof(Sym));
      m->keys[at] = k;
      m->used[at] = 1;
      m->len++;
      return 1;
    }
  }
  return -1;
}

static Sym *rmap_get(RMap *m, long k)
{
  long at = rmap_find(m, k);
  return at < 0 ? NULL : m->recs[at];
}

static long rmap_has(RMap *m, long k) { return rmap_find(m, k) >= 0; }

static long rmap_del(RMap *m, long k)
{
  long at = rmap_find(m, k);
  if (at < 0) return 0;
  m->used[at] = 0;
  free(m->recs[at]);
  m->recs[at] = NULL;
  m->len--;
  return 1;
}

int main(void)
{
  RMap syms;
  Sym s;
  Sym *back;
  long i, len, sum, found;

  rmap_init(&syms, 4096);
  printf("esize %ld\n", (long)sizeof(Sym));
  for (i = 0; i < 64; i++) {
    s.kind = i % 3;
    s.addr = 1000 + i * 4;
    snprintf(s.name, sizeof s.name, "sym%c%c", (char)('a' + i % 26), (char)('0' + i % 10));
    if (rmap_put(&syms, i, &s) != 1) return 2;
  }
  printf("len %ld\n", syms.len);
  back = rmap_get(&syms, 0);
  printf("s0 %ld %ld %s\n", back->kind, back->addr, back->name);
  back = rmap_get(&syms, 5);
  printf("s5 %ld %ld %s\n", back->kind, back->addr, back->name);
  back = rmap_get(&syms, 63);
  printf("s63 %ld %ld %s\n", back->kind, back->addr, back->name);
  sum = 0;
  for (i = 0; i < 64; i++) {
    back = rmap_get(&syms, i);
    if (!back) return 3;
    sum += back->kind * 100 + back->addr;
  }
  printf("sum %ld\n", sum);
  s.kind = 9;
  s.addr = 7777;
  snprintf(s.name, sizeof s.name, "%s", "repl");
  printf("replace %ld\n", rmap_put(&syms, 5, &s));
  back = rmap_get(&syms, 5);
  printf("s5b %ld %ld %s\n", back->kind, back->addr, back->name);
  printf("len2 %ld\n", syms.len);
  printf("missing %ld\n", rmap_has(&syms, 100));
  printf("get_missing %ld\n", rmap_get(&syms, 100) == NULL);
  printf("del %ld\n", rmap_del(&syms, 7));
  printf("del_again %ld\n", rmap_del(&syms, 7));
  printf("len3 %ld\n", syms.len);
  printf("has_deleted %ld\n", rmap_has(&syms, 7));
  found = 0;
  for (i = 0; i < 64; i++) if (rmap_has(&syms, i)) found++;
  printf("found %ld\n", found);
  len = syms.len;
  check(len == 63, 1);
  check(found == 63, 2);
  return fails ? 1 : 42;
}
