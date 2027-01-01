// Reading numbers out of a line of text with the stdlib's string functions: a
// space-separated list, walked with StrChr and parsed with StrToI64, then formatted
// back with I64ToStr to prove the round trip. The answer is the sum modulo 256.
#include "../stdlib/std.HC"

U8 line[128];
U8 num[24];

I64 Main()
{
  I64 at, end, i, n, sum, count, back;
  U8 *text;
  MemInit();
  text = "17 4 92 33 8 61 5 120 44 9";
  StrCopy(line, text, 128);
  at = 0;
  sum = 0;
  count = 0;
  while (line[at]) {
    while (line[at] == ' ')
      at++;
    if (!line[at])
      break;
    end = StrChr(&line[at], ' ');
    if (end < 0)
      end = StrLen(&line[at]);
    for (i = 0; i < end && i < 23; i++)
      num[i] = line[at + i];
    num[i] = 0;
    n = StrToI64(num);
    sum = sum + n;
    count++;
    I64ToStr(num, n);
    back = StrToI64(num);
    if (back != n)
      return 1;
    at = at + end;
  }
  "count %d sum %d\n", count, sum;
  return sum % 256;
}
