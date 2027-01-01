// A symbol table keyed by name: records of {kind, address, size} under identifiers. The
// name buffer is overwritten between inserts, which is the point - the table copies the
// key and the record, so nothing it holds points at the caller's stack.
#include "../std.HC"

I64 fails;

U0 Check(I64 ok, I64 id)
{
  if (!ok) {
    fails = fails + 1;
    "FAIL %d\n", id;
  }
}

class Symbol
{
  I64 kind;
  I64 addr;
  I64 size;
};

SMapR syms;
U8 name[24];

I64 Main()
{
  Symbol s;
  Symbol *back;
  I64 i, sum, found, kinds;
  MemInit();
  if (!SMapRInit(&syms, 4, sizeof(Symbol)))
    return 1;
  "esize %d\n", SMapRSize(&syms);
  for (i = 0; i < 40; i++) {
    StrCopy(name, "var", 24);
    name[3] = (U8)('a' + i % 26);
    name[4] = (U8)('0' + i % 10);
    name[5] = 0;
    s.kind = i % 4;
    s.addr = 2000 + i * 8;
    s.size = 1 + i % 3;
    if (SMapRPut(&syms, name, (U8 *)&s) != 1)
      return 2;
  }
  "len %d\n", SMapRLen(&syms);
  StrCopy(name, "vara0", 24);
  back = (Symbol *)SMapRGet(&syms, "vara0");
  "a0 %d %d %d\n", back->kind, back->addr, back->size;
  back = (Symbol *)SMapRGet(&syms, "vare4");
  "e4 %d %d %d\n", back->kind, back->addr, back->size;
  sum = 0;
  kinds = 0;
  for (i = 0; i < 40; i++) {
    StrCopy(name, "var", 24);
    name[3] = (U8)('a' + i % 26);
    name[4] = (U8)('0' + i % 10);
    name[5] = 0;
    back = (Symbol *)SMapRGet(&syms, name);
    if (back == NULL)
      return 3;
    sum = sum + back->addr + back->size;
    if (back->kind == 2)
      kinds++;
  }
  "sum %d\n", sum;
  "kinds2 %d\n", kinds;
  s.kind = 9;
  s.addr = 65535;
  s.size = 16;
  "replace %d\n", SMapRPut(&syms, "vara0", (U8 *)&s);
  back = (Symbol *)SMapRGet(&syms, "vara0");
  "a0b %d %d %d\n", back->kind, back->addr, back->size;
  "len2 %d\n", SMapRLen(&syms);
  "missing %d\n", SMapRHas(&syms, "nope");
  "get_missing %d\n", SMapRGet(&syms, "nope") == NULL;
  "del %d\n", SMapRDel(&syms, "varb1");
  "del_again %d\n", SMapRDel(&syms, "varb1");
  "len3 %d\n", SMapRLen(&syms);
  "has_deleted %d\n", SMapRHas(&syms, "varb1");
  found = 0;
  for (i = 0; i < 40; i++) {
    StrCopy(name, "var", 24);
    name[3] = (U8)('a' + i % 26);
    name[4] = (U8)('0' + i % 10);
    name[5] = 0;
    if (SMapRHas(&syms, name))
      found++;
  }
  "found %d\n", found;
  Check(SMapRLen(&syms) == 39, 1);
  Check(found == 39, 2);
  if (fails)
    return 1;
  return 42;
}
