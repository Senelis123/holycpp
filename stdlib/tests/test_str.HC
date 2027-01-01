// Strings: length, order, copy with truncation, search, and the number conversions.
// Every answer here is printed, so a C twin using strlen/strcmp/strstr/snprintf has
// something exact to disagree with.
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
  U8 buf[32];
  U8 small[6];
  U8 *s;
  U8 *t;
  Str t2;
  I64 n;
  s = "hello world";
  t = "hello";
  "len %d\n", StrLen(s);
  "len_empty %d\n", StrLen("");
  "cmp_lt %d\n", StrCmp("abc", "abd");
  "cmp_eq %d\n", StrCmp("abc", "abc");
  "cmp_gt %d\n", StrCmp("abd", "abc");
  "cmp_prefix %d\n", StrCmp("abc", "abcd");
  "eq %d\n", StrEq(s, s);
  "neq %d\n", StrEq(s, t);
  "copy %d\n", StrCopy(buf, s, 32);
  "copy_text %s\n", buf;
  "trunc %d\n", StrCopy(small, s, 6);
  "trunc_text %s\n", small;
  StrCopy(buf, "ab", 32);
  "cat %d\n", StrCat(buf, "cdef", 32);
  "cat_text %s\n", buf;
  "cat_trunc %d\n", StrCat(buf, "ghijklmnop", 8);
  "cat_trunc_text %s\n", buf;
  "find %d\n", StrFind(s, "world");
  "find_none %d\n", StrFind(s, "zzz");
  "find_empty %d\n", StrFind(s, "");
  "find_self %d\n", StrFind(s, s);
  "chr %d\n", StrChr(s, 'w');
  "chr_none %d\n", StrChr(s, 'z');
  "starts %d\n", StrStartsWith(s, "hell");
  "starts_no %d\n", StrStartsWith(s, "world");
  "to_i64 %d\n", StrToI64("  42");
  "to_i64_neg %d\n", StrToI64("-1234");
  "to_i64_none %d\n", StrToI64("abc");
  "to_i64_part %d\n", StrToI64("77abc");
  n = I64ToStr(buf, 0);
  "itoa_0 %d %s\n", n, buf;
  n = I64ToStr(buf, 1234567);
  "itoa_1 %d %s\n", n, buf;
  n = I64ToStr(buf, -98765);
  "itoa_2 %d %s\n", n, buf;
  StrCopy(buf, "abcdef", 32);
  StrReverse(buf);
  "reverse %s\n", buf;
  "count %d\n", StrCount("banana", "an");
  "count_none %d\n", StrCount("banana", "zz");
  StrInit(&t2, 4);
  "str_init %d\n", StrSize(&t2);
  "str_assign %d\n", StrAssign(&t2, "hello");
  "str_text %s\n", StrText(&t2);
  "str_append %d\n", StrAppend(&t2, " world");
  "str_append_text %s\n", StrText(&t2);
  "str_appendchar %d\n", StrAppendChar(&t2, '!');
  "str_appendchar_text %s\n", StrText(&t2);
  "str_size %d\n", StrSize(&t2);
  "str_equals %d\n", StrEquals(&t2, "hello world!");
  "str_equals_no %d\n", StrEquals(&t2, "hello");
  "str_index %d\n", StrIndexOf(&t2, "world");
  "str_index_none %d\n", StrIndexOf(&t2, "zzz");
  StrFree(&t2);
  "str_free_size %d\n", StrSize(&t2);
  "str_free_text %s\n", StrText(&t2);
  Check(StrLen(s) == 11, 1);
  Check(StrCmp("abc", "abc") == 0, 2);
  if (fails)
    return 1;
  return 42;
}
