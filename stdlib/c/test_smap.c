/* The C twin of tests/test_smap.HC: a string-keyed table that does not hash - a list of
   strdup'd keys scanned with strcmp - so a key the hash table interns in the wrong slot
   or compares wrongly has nowhere to hide. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char **keys; long *vals; unsigned char *used; long cap; long len; } SMap;

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static int smap_init(SMap *m, long want)
{
  m->cap = want < 8 ? 8 : want;
  m->keys = calloc((size_t)m->cap, sizeof(char *));
  m->vals = calloc((size_t)m->cap, sizeof(long));
  m->used = calloc((size_t)m->cap, 1);
  m->len = 0;
  return m->keys && m->vals && m->used;
}

static long smap_find(SMap *m, const char *key)
{
  long i;
  for (i = 0; i < m->cap; i++)
    if (m->used[i] && strcmp(m->keys[i], key) == 0) return i;
  return -1;
}

static long smap_put(SMap *m, const char *key, long v)
{
  long at = smap_find(m, key);
  if (at >= 0) { m->vals[at] = v; return 0; }
  for (at = 0; at < m->cap; at++) {
    if (!m->used[at]) {
      m->keys[at] = strdup(key);
      m->vals[at] = v;
      m->used[at] = 1;
      m->len++;
      return 1;
    }
  }
  return -1;
}

static long smap_get(SMap *m, const char *key, long *out)
{
  long at = smap_find(m, key);
  if (at < 0) return 0;
  *out = m->vals[at];
  return 1;
}

static long smap_has(SMap *m, const char *key) { return smap_find(m, key) >= 0; }

static long smap_del(SMap *m, const char *key)
{
  long at = smap_find(m, key);
  if (at < 0) return 0;
  m->used[at] = 0;
  free(m->keys[at]);
  m->keys[at] = NULL;
  m->len--;
  return 1;
}

static long smap_value_sum(SMap *m)
{
  long i, s = 0;
  for (i = 0; i < m->cap; i++) if (m->used[i]) s += m->vals[i];
  return s;
}

static long smap_key_bytes(SMap *m)
{
  long i, s = 0;
  for (i = 0; i < m->cap; i++) if (m->used[i]) s += (long)strlen(m->keys[i]);
  return s;
}

int main(void)
{
  SMap counts;
  char text[128], word[32];
  long at, end, i, n, sum, out, distinct, keybytes;
  const char *src = "the quick brown fox jumps over the lazy dog the fox";

  smap_init(&counts, 4096);
  snprintf(text, sizeof text, "%s", src);
  at = 0;
  sum = 0;
  while (text[at]) {
    while (text[at] == ' ') at++;
    if (!text[at]) break;
    {
      const char *space = strchr(text + at, ' ');
      end = space ? (long)(space - (text + at)) : (long)strlen(text + at);
    }
    for (i = 0; i < end && i < 31; i++) word[i] = text[at + i];
    word[i] = 0;
    out = 0;
    if (smap_get(&counts, word, &out)) smap_put(&counts, word, out + 1);
    else smap_put(&counts, word, 1);
    sum++;
    at += end;
  }
  printf("words %ld\n", sum);
  printf("distinct %ld\n", counts.len);
  printf("value_sum %ld\n", smap_value_sum(&counts));
  printf("key_bytes %ld\n", smap_key_bytes(&counts));
  printf("the %ld\n", smap_get(&counts, "the", &out));
  printf("the_value %ld\n", out);
  printf("fox_value %ld\n", smap_get(&counts, "fox", &out));
  printf("fox_count %ld\n", out);
  printf("dog_count %ld\n", smap_get(&counts, "dog", &out));
  printf("dog_value %ld\n", out);
  printf("absent %ld\n", smap_has(&counts, "cat"));
  printf("present %ld\n", smap_has(&counts, "lazy"));
  printf("del %ld\n", smap_del(&counts, "the"));
  printf("del_again %ld\n", smap_del(&counts, "the"));
  printf("len_after_del %ld\n", counts.len);
  printf("sum_after_del %ld\n", smap_value_sum(&counts));
  printf("has_deleted %ld\n", smap_has(&counts, "the"));
  printf("empty_key %ld\n", smap_has(&counts, ""));
  distinct = counts.len;
  keybytes = smap_key_bytes(&counts);
  printf("recheck %ld %ld\n", distinct, keybytes);
  check(distinct == 7, 1);
  check(smap_value_sum(&counts) == 8, 2);
  return fails ? 1 : 42;
}
