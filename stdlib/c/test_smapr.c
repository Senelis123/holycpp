/* The C twin of tests/test_smapr.HC: a symbol table that does not hash - a flat list of
   strdup'd names with malloc'd records, compared with strcmp. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { long kind, addr, size; } Symbol;

typedef struct { char **keys; Symbol **recs; unsigned char *used; long cap; long len; } SMapR;

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static int smapr_init(SMapR *m, long want)
{
  m->cap = want < 8 ? 8 : want;
  m->keys = calloc((size_t)m->cap, sizeof(char *));
  m->recs = calloc((size_t)m->cap, sizeof(Symbol *));
  m->used = calloc((size_t)m->cap, 1);
  m->len = 0;
  return m->keys && m->recs && m->used;
}

static long smapr_find(SMapR *m, const char *key)
{
  long i;
  for (i = 0; i < m->cap; i++)
    if (m->used[i] && strcmp(m->keys[i], key) == 0) return i;
  return -1;
}

static long smapr_put(SMapR *m, const char *key, const Symbol *rec)
{
  long at = smapr_find(m, key);
  if (at >= 0) { memcpy(m->recs[at], rec, sizeof(Symbol)); return 0; }
  for (at = 0; at < m->cap; at++) {
    if (!m->used[at]) {
      m->keys[at] = strdup(key);
      m->recs[at] = malloc(sizeof(Symbol));
      memcpy(m->recs[at], rec, sizeof(Symbol));
      m->used[at] = 1;
      m->len++;
      return 1;
    }
  }
  return -1;
}

static Symbol *smapr_get(SMapR *m, const char *key)
{
  long at = smapr_find(m, key);
  return at < 0 ? NULL : m->recs[at];
}

static long smapr_has(SMapR *m, const char *key) { return smapr_find(m, key) >= 0; }

static long smapr_del(SMapR *m, const char *key)
{
  long at = smapr_find(m, key);
  if (at < 0) return 0;
  m->used[at] = 0;
  free(m->recs[at]);
  free(m->keys[at]);
  m->recs[at] = NULL;
  m->keys[at] = NULL;
  m->len--;
  return 1;
}

static void make_name(char *name, long i)
{
  snprintf(name, 24, "var%c%c", (char)('a' + i % 26), (char)('0' + i % 10));
}

int main(void)
{
  SMapR syms;
  Symbol s;
  Symbol *back;
  char name[24];
  long i, sum, found, kinds;

  smapr_init(&syms, 4096);
  printf("esize %ld\n", (long)sizeof(Symbol));
  for (i = 0; i < 40; i++) {
    make_name(name, i);
    s.kind = i % 4;
    s.addr = 2000 + i * 8;
    s.size = 1 + i % 3;
    if (smapr_put(&syms, name, &s) != 1) return 2;
  }
  printf("len %ld\n", syms.len);
  back = smapr_get(&syms, "vara0");
  printf("a0 %ld %ld %ld\n", back->kind, back->addr, back->size);
  back = smapr_get(&syms, "vare4");
  printf("e4 %ld %ld %ld\n", back->kind, back->addr, back->size);
  sum = 0;
  kinds = 0;
  for (i = 0; i < 40; i++) {
    make_name(name, i);
    back = smapr_get(&syms, name);
    if (!back) return 3;
    sum += back->addr + back->size;
    if (back->kind == 2) kinds++;
  }
  printf("sum %ld\n", sum);
  printf("kinds2 %ld\n", kinds);
  s.kind = 9;
  s.addr = 65535;
  s.size = 16;
  printf("replace %ld\n", smapr_put(&syms, "vara0", &s));
  back = smapr_get(&syms, "vara0");
  printf("a0b %ld %ld %ld\n", back->kind, back->addr, back->size);
  printf("len2 %ld\n", syms.len);
  printf("missing %ld\n", smapr_has(&syms, "nope"));
  printf("get_missing %ld\n", smapr_get(&syms, "nope") == NULL);
  printf("del %ld\n", smapr_del(&syms, "varb1"));
  printf("del_again %ld\n", smapr_del(&syms, "varb1"));
  printf("len3 %ld\n", syms.len);
  printf("has_deleted %ld\n", smapr_has(&syms, "varb1"));
  found = 0;
  for (i = 0; i < 40; i++) {
    make_name(name, i);
    if (smapr_has(&syms, name)) found++;
  }
  printf("found %ld\n", found);
  check(syms.len == 39, 1);
  check(found == 39, 2);
  return fails ? 1 : 42;
}
