/* The C twin of tests/test_str.HC: libc does the work here - strlen, strcmp, strstr,
   strchr, snprintf, strtoll - and the lines have to come out the same. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static long str_len(const char *s) { return s ? (long)strlen(s) : 0; }

static long str_cmp(const char *a, const char *b)
{
  int c = strcmp(a, b);
  return c < 0 ? -1 : (c > 0 ? 1 : 0);
}

static long str_copy(char *dst, const char *src, long cap)
{
  long n = str_len(src), i = 0;
  if (cap < 1) return n;
  while (i < cap - 1 && src[i]) { dst[i] = src[i]; i++; }
  dst[i] = 0;
  return n;
}

static long str_cat(char *dst, const char *src, long cap)
{
  long at = str_len(dst), i = 0;
  while (src[i] && at + i < cap - 1) { dst[at + i] = src[i]; i++; }
  if (cap > 0) dst[at + i] = 0;
  return at + i;
}

static long str_find(const char *hay, const char *needle)
{
  const char *p;
  if (needle[0] == 0) return 0;
  p = strstr(hay, needle);
  return p ? (long)(p - hay) : -1;
}

static long str_chr(const char *s, int c)
{
  const char *p = strchr(s, c);
  return p ? (long)(p - s) : -1;
}

static long str_starts(const char *s, const char *prefix)
{
  return strncmp(s, prefix, strlen(prefix)) == 0;
}

static long str_to_i64(const char *s) { return (long)strtoll(s, NULL, 10); }

static long i64_to_str(char *buf, long v) { return (long)snprintf(buf, 24, "%ld", v); }

static void str_reverse(char *s)
{
  long n = str_len(s), i;
  char t;
  for (i = 0; i < n / 2; i++) { t = s[i]; s[i] = s[n - 1 - i]; s[n - 1 - i] = t; }
}

static long str_count(const char *hay, const char *needle)
{
  long n = 0, at = 0, i, nl;
  if (needle[0] == 0) return 0;
  nl = str_len(needle);
  while (hay[at]) {
    i = str_find(hay + at, needle);
    if (i < 0) break;
    n++;
    at += i + nl;
  }
  return n;
}

typedef struct { char *data; long len, cap; } Str;

static void str_init(Str *s, long cap)
{
  if (cap < 8) cap = 8;
  s->data = malloc((size_t)cap);
  s->len = 0;
  s->cap = cap;
  s->data[0] = 0;
}

static int str_reserve(Str *s, long need)
{
  long cap;
  char *grown;
  if (s->cap >= need) return 1;
  cap = s->cap < 8 ? 8 : s->cap;
  while (cap < need) cap *= 2;
  grown = realloc(s->data, (size_t)cap);
  if (!grown) return 0;
  s->data = grown;
  s->cap = cap;
  return 1;
}

static long str_assign(Str *s, const char *text)
{
  long n = str_len(text);
  if (!str_reserve(s, n + 1)) return -1;
  memcpy(s->data, text, (size_t)n + 1);
  s->len = n;
  return n;
}

static long str_append(Str *s, const char *text)
{
  long n = str_len(text);
  if (!str_reserve(s, s->len + n + 1)) return -1;
  memcpy(s->data + s->len, text, (size_t)n + 1);
  s->len += n;
  return s->len;
}

static long str_append_char(Str *s, int c)
{
  if (!str_reserve(s, s->len + 2)) return -1;
  s->data[s->len] = (char)c;
  s->len++;
  s->data[s->len] = 0;
  return s->len;
}

static const char *str_text(Str *s) { return s->data ? s->data : ""; }
static long str_size(Str *s) { return s->len; }
static long str_equals(Str *s, const char *text) { return strcmp(str_text(s), text) == 0; }
static long str_index_of(Str *s, const char *needle) { return str_find(str_text(s), needle); }

static void str_free(Str *s)
{
  free(s->data);
  s->data = NULL;
  s->len = 0;
  s->cap = 0;
}

int main(void)
{
  char buf[32], small[6];
  const char *s = "hello world", *t = "hello";
  Str t2;
  long n;

  printf("len %ld\n", str_len(s));
  printf("len_empty %ld\n", str_len(""));
  printf("cmp_lt %ld\n", str_cmp("abc", "abd"));
  printf("cmp_eq %ld\n", str_cmp("abc", "abc"));
  printf("cmp_gt %ld\n", str_cmp("abd", "abc"));
  printf("cmp_prefix %ld\n", str_cmp("abc", "abcd"));
  printf("eq %ld\n", str_cmp(s, s) == 0);
  printf("neq %ld\n", str_cmp(s, t) == 0);
  printf("copy %ld\n", str_copy(buf, s, 32));
  printf("copy_text %s\n", buf);
  printf("trunc %ld\n", str_copy(small, s, 6));
  printf("trunc_text %s\n", small);
  str_copy(buf, "ab", 32);
  printf("cat %ld\n", str_cat(buf, "cdef", 32));
  printf("cat_text %s\n", buf);
  printf("cat_trunc %ld\n", str_cat(buf, "ghijklmnop", 8));
  printf("cat_trunc_text %s\n", buf);
  printf("find %ld\n", str_find(s, "world"));
  printf("find_none %ld\n", str_find(s, "zzz"));
  printf("find_empty %ld\n", str_find(s, ""));
  printf("find_self %ld\n", str_find(s, s));
  printf("chr %ld\n", str_chr(s, 'w'));
  printf("chr_none %ld\n", str_chr(s, 'z'));
  printf("starts %ld\n", str_starts(s, "hell"));
  printf("starts_no %ld\n", str_starts(s, "world"));
  printf("to_i64 %ld\n", str_to_i64("  42"));
  printf("to_i64_neg %ld\n", str_to_i64("-1234"));
  printf("to_i64_none %ld\n", str_to_i64("abc"));
  printf("to_i64_part %ld\n", str_to_i64("77abc"));
  n = i64_to_str(buf, 0);
  printf("itoa_0 %ld %s\n", n, buf);
  n = i64_to_str(buf, 1234567);
  printf("itoa_1 %ld %s\n", n, buf);
  n = i64_to_str(buf, -98765);
  printf("itoa_2 %ld %s\n", n, buf);
  str_copy(buf, "abcdef", 32);
  str_reverse(buf);
  printf("reverse %s\n", buf);
  printf("count %ld\n", str_count("banana", "an"));
  printf("count_none %ld\n", str_count("banana", "zz"));
  str_init(&t2, 4);
  printf("str_init %ld\n", str_size(&t2));
  printf("str_assign %ld\n", str_assign(&t2, "hello"));
  printf("str_text %s\n", str_text(&t2));
  printf("str_append %ld\n", str_append(&t2, " world"));
  printf("str_append_text %s\n", str_text(&t2));
  printf("str_appendchar %ld\n", str_append_char(&t2, '!'));
  printf("str_appendchar_text %s\n", str_text(&t2));
  printf("str_size %ld\n", str_size(&t2));
  printf("str_equals %ld\n", str_equals(&t2, "hello world!"));
  printf("str_equals_no %ld\n", str_equals(&t2, "hello"));
  printf("str_index %ld\n", str_index_of(&t2, "world"));
  printf("str_index_none %ld\n", str_index_of(&t2, "zzz"));
  str_free(&t2);
  printf("str_free_size %ld\n", str_size(&t2));
  printf("str_free_text %s\n", str_text(&t2));
  check(str_len(s) == 11, 1);
  check(str_cmp("abc", "abc") == 0, 2);
  return fails ? 1 : 42;
}
