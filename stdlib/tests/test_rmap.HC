// A symbol table: records of {kind, address, name} keyed by symbol id. Every put copies
// the record by size, so the local `Sym` is overwritten between inserts and the table
// still holds what it was given.
#include "../std.HC"

I64 fails;

U0 Check(I64 ok, I64 id)
{
  if (!ok) {
    fails = fails + 1;
    "FAIL %d\n", id;
  }
}

class Sym
{
  I64 kind;
  I64 addr;
  U8 name[8];
};

RMap syms;

I64 Main()
{
  Sym s;
  U8 *raw;
  Sym *back;
  I64 i, len, sum, found;
  MemInit();
  if (!RMapInit(&syms, 4, sizeof(Sym)))
    return 1;
  "esize %d\n", RMapSize(&syms);
  for (i = 0; i < 64; i++) {
    s.kind = i % 3;
    s.addr = 1000 + i * 4;
    StrCopy(s.name, "sym", 8);
    s.name[3] = (U8)('a' + i % 26);
    s.name[4] = (U8)('0' + i % 10);
    s.name[5] = 0;
    if (RMapPut(&syms, i, (U8 *)&s) != 1)
      return 2;
  }
  "len %d\n", RMapLen(&syms);
  raw = RMapGet(&syms, 0);
  back = (Sym *)raw;
  "s0 %d %d %s\n", back->kind, back->addr, back->name;
  raw = RMapGet(&syms, 5);
  back = (Sym *)raw;
  "s5 %d %d %s\n", back->kind, back->addr, back->name;
  raw = RMapGet(&syms, 63);
  back = (Sym *)raw;
  "s63 %d %d %s\n", back->kind, back->addr, back->name;
  sum = 0;
  for (i = 0; i < 64; i++) {
    back = (Sym *)RMapGet(&syms, i);
    if (back == NULL)
      return 3;
    sum = sum + back->kind * 100 + back->addr;
  }
  "sum %d\n", sum;
  s.kind = 9;
  s.addr = 7777;
  StrCopy(s.name, "repl", 8);
  "replace %d\n", RMapPut(&syms, 5, (U8 *)&s);
  back = (Sym *)RMapGet(&syms, 5);
  "s5b %d %d %s\n", back->kind, back->addr, back->name;
  "len2 %d\n", RMapLen(&syms);
  "missing %d\n", RMapHas(&syms, 100);
  "get_missing %d\n", RMapGet(&syms, 100) == NULL;
  "del %d\n", RMapDel(&syms, 7);
  "del_again %d\n", RMapDel(&syms, 7);
  "len3 %d\n", RMapLen(&syms);
  "has_deleted %d\n", RMapHas(&syms, 7);
  found = 0;
  for (i = 0; i < 64; i++)
    if (RMapHas(&syms, i))
      found++;
  "found %d\n", found;
  len = RMapLen(&syms);
  Check(len == 63, 1);
  Check(found == 63, 2);
  if (fails)
    return 1;
  return 42;
}
