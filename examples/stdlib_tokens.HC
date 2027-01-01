// A tiny config parser: one line of name=value pairs, split with the stdlib's string
// functions, each value parsed with StrToI64, and the names collected into a Str while
// the numbers are summed. The answer is the sum of name length times value, modulo 251,
// which an independent computation of the same text also gives.
#include "../stdlib/std.HC"

U8 text[96];
U8 word[24];
Str names;

I64 Main()
{
  I64 at, end, i, eq, value, sum, count, checksum;
  MemInit();
  StrInit(&names, 16);
  StrCopy(text, "alpha=3 beta=12 gamma=7 delta=40 epsilon=100", 96);
  at = 0;
  sum = 0;
  count = 0;
  checksum = 0;
  while (text[at]) {
    while (text[at] == ' ')
      at++;
    if (!text[at])
      break;
    end = StrChr(&text[at], ' ');
    if (end < 0)
      end = StrLen(&text[at]);
    for (i = 0; i < end && i < 23; i++)
      word[i] = text[at + i];
    word[i] = 0;
    eq = StrChr(word, '=');
    if (eq < 0)
      return 1;
    value = StrToI64(&word[eq + 1]);
    word[eq] = 0;
    sum = sum + value;
    checksum = checksum + eq * value;
    if (count)
      StrAppend(&names, " ");
    StrAppend(&names, word);
    count++;
    at = at + end;
  }
  "tokens %d sum %d\n", count, sum;
  "names %s\n", StrText(&names);
  if (count != 5 || sum != 162)
    return 2;
  StrFree(&names);
  return checksum % 251;
}
