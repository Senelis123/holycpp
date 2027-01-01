// map.HC - a hash map from I64 to I64, open addressing, no allocation per key.
//
// The table is three parallel arrays: the keys, the values, and a state byte per slot
// (0 empty, 1 used, 2 a tombstone a delete left behind). Probing is linear, the load
// factor is held under 3/4, and growing rehashes into a fresh block, which is also
// where the tombstones go away.
//
// The hash is a xorshift-multiply mix on the key's bits. It is not cryptographic and
// does not need to be; it needs to put 0, 1, 2, ... in different slots, which it does.
#ifndef HC_MAP_HC
#define HC_MAP_HC
#include "mem.HC"
#include "str.HC"

class Map
{
  I64 *keys;
  I64 *vals;
  U8 *state;
  I64 cap;
  I64 len;
  I64 tomb;
};

U64 MapHash(U64 v)
{
  U64 h;
  h = v;
  h = h ^ (h >> 33);
  h = h * 0x01000193;
  h = h ^ (h >> 29);
  h = h * 0x85ebca6b;
  h = h ^ (h >> 32);
  return h;
}

// The capacity actually used: `want` rounded up to a power of two, at least 8, so the
// slot index is a mask instead of a divide.
I64 MapCapFor(I64 want)
{
  I64 cap;
  cap = 8;
  while (cap < want)
    cap = cap * 2;
  return cap;
}

// 1 when the table is ready, 0 when the arena could not hold it. A map that failed to
// start has cap 0 and refuses every put rather than writing through a null pointer.
I64 MapInit(Map *m, I64 want)
{
  I64 cap;
  cap = MapCapFor(want);
  m->keys = (I64 *)MemAlloc(cap * sizeof(I64));
  m->vals = (I64 *)MemAlloc(cap * sizeof(I64));
  m->state = (U8 *)MemAlloc(cap);
  m->cap = 0;
  m->len = 0;
  m->tomb = 0;
  if (m->keys == NULL || m->vals == NULL || m->state == NULL)
    return 0;
  m->cap = cap;
  return 1;
}

I64 MapLen(Map *m)
{
  return m->len;
}

I64 MapCap(Map *m)
{
  return m->cap;
}

// The slot `k` lives in, or the slot it would be inserted into. `*found` is 1 when the
// key is already there. Answers -1 when the table is unusable.
I64 MapSlot(Map *m, I64 k, I64 *found)
{
  U64 h;
  I64 mask;
  I64 at;
  I64 i;
  I64 first_tomb;
  if (m->cap < 1) {
    *found = 0;
    return -1;
  }
  mask = m->cap - 1;
  h = MapHash((U64)k);
  at = (I64)(h & (U64)mask);
  first_tomb = -1;
  for (i = 0; i < m->cap; i++) {
    if (m->state[at] == 0) {
      *found = 0;
      if (first_tomb >= 0)
        return first_tomb;
      return at;
    }
    if (m->state[at] == 1 && m->keys[at] == k) {
      *found = 1;
      return at;
    }
    if (m->state[at] == 2 && first_tomb < 0)
      first_tomb = at;
    at = (at + 1) & mask;
  }
  *found = 0;
  return first_tomb;
}

// The table moved into a block twice the size, tombstones dropped. 1 on success.
I64 MapGrow(Map *m)
{
  Map bigger;
  I64 i;
  I64 found;
  I64 slot;
  if (!MapInit(&bigger, m->cap * 2))
    return 0;
  for (i = 0; i < m->cap; i++) {
    if (m->state[i] == 1) {
      slot = MapSlot(&bigger, m->keys[i], &found);
      bigger.keys[slot] = m->keys[i];
      bigger.vals[slot] = m->vals[i];
      bigger.state[slot] = 1;
      bigger.len = bigger.len + 1;
    }
  }
  m->keys = bigger.keys;
  m->vals = bigger.vals;
  m->state = bigger.state;
  m->cap = bigger.cap;
  m->len = bigger.len;
  m->tomb = 0;
  return 1;
}

// 1 when the key was new, 0 when an existing value was replaced, -1 when the table
// could not grow.
I64 MapPut(Map *m, I64 k, I64 v)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return -1;
  if ((m->len + m->tomb + 1) * 4 >= m->cap * 3) {
    if (!MapGrow(m))
      return -1;
  }
  slot = MapSlot(m, k, &found);
  if (slot < 0)
    return -1;
  if (found) {
    m->vals[slot] = v;
    return 0;
  }
  if (m->state[slot] == 2)
    m->tomb = m->tomb - 1;
  m->keys[slot] = k;
  m->vals[slot] = v;
  m->state[slot] = 1;
  m->len = m->len + 1;
  return 1;
}

// 1 when the key is there, and its value into `*out`.
I64 MapGet(Map *m, I64 k, I64 *out)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = MapSlot(m, k, &found);
  if (slot < 0 || !found)
    return 0;
  *out = m->vals[slot];
  return 1;
}

I64 MapHas(Map *m, I64 k)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = MapSlot(m, k, &found);
  if (slot < 0)
    return 0;
  return found;
}

// 1 when the key was there and is now gone, 0 when it was not there at all.
I64 MapDel(Map *m, I64 k)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = MapSlot(m, k, &found);
  if (slot < 0 || !found)
    return 0;
  m->state[slot] = 2;
  m->len = m->len - 1;
  m->tomb = m->tomb + 1;
  return 1;
}

// Every slot cleared, the same block reused.
U0 MapClear(Map *m)
{
  I64 i;
  for (i = 0; i < m->cap; i++)
    m->state[i] = 0;
  m->len = 0;
  m->tomb = 0;
}

// The sum of the values, so a test can compare a whole table with one number.
I64 MapValueSum(Map *m)
{
  I64 i;
  I64 sum;
  sum = 0;
  for (i = 0; i < m->cap; i++)
    if (m->state[i] == 1)
      sum = sum + m->vals[i];
  return sum;
}


// ---- SMap: the same table with strings for keys ----------------------------------
//
// A compiler lives on string tables - keywords, identifiers, interned names - so the
// map above is not much use without a version that takes a `U8*`. The key is copied
// into the arena on the way in, so a caller's buffer can be reused or overwritten
// afterwards and the table keeps the text it was given.
class SMap
{
  U8 **keys;
  I64 *vals;
  U8 *state;
  I64 cap;
  I64 len;
  I64 tomb;
  I64 mark;
};

// FNV-1a over the bytes, then a final mix so short keys spread out.
U64 SMapHash(U8 *s)
{
  U64 h;
  I64 i;
  h = 0x811c9dc5;
  for (i = 0; s[i]; i++) {
    h = h ^ (U64)s[i];
    h = h * 0x01000193;
  }
  h = h ^ (h >> 16);
  h = h * 0x85ebca6b;
  h = h ^ (h >> 13);
  return h;
}

I64 SMapInit(SMap *m, I64 want)
{
  I64 cap;
  cap = MapCapFor(want);
  m->keys = (U8 **)MemAlloc(cap * sizeof(U8 *));
  m->vals = (I64 *)MemAlloc(cap * sizeof(I64));
  m->state = (U8 *)MemAlloc(cap);
  m->cap = 0;
  m->len = 0;
  m->tomb = 0;
  m->mark = 0;
  if (m->keys == NULL || m->vals == NULL || m->state == NULL)
    return 0;
  m->cap = cap;
  return 1;
}

I64 SMapSlot(SMap *m, U8 *key, I64 *found)
{
  U64 h;
  I64 mask;
  I64 at;
  I64 i;
  I64 first_tomb;
  if (m->cap < 1) {
    *found = 0;
    return -1;
  }
  mask = m->cap - 1;
  h = SMapHash(key);
  at = (I64)(h & (U64)mask);
  first_tomb = -1;
  for (i = 0; i < m->cap; i++) {
    if (m->state[at] == 0) {
      *found = 0;
      if (first_tomb >= 0)
        return first_tomb;
      return at;
    }
    if (m->state[at] == 1 && StrCmp(m->keys[at], key) == 0) {
      *found = 1;
      return at;
    }
    if (m->state[at] == 2 && first_tomb < 0)
      first_tomb = at;
    at = (at + 1) & mask;
  }
  *found = 0;
  return first_tomb;
}

I64 SMapGrow(SMap *m)
{
  SMap bigger;
  I64 i;
  I64 found;
  I64 slot;
  if (!SMapInit(&bigger, m->cap * 2))
    return 0;
  for (i = 0; i < m->cap; i++) {
    if (m->state[i] == 1) {
      slot = SMapSlot(&bigger, m->keys[i], &found);
      bigger.keys[slot] = m->keys[i];
      bigger.vals[slot] = m->vals[i];
      bigger.state[slot] = 1;
      bigger.len = bigger.len + 1;
    }
  }
  m->keys = bigger.keys;
  m->vals = bigger.vals;
  m->state = bigger.state;
  m->cap = bigger.cap;
  m->len = bigger.len;
  m->tomb = 0;
  return 1;
}

// The key copied into the arena, so the caller keeps ownership of its own buffer.
U8 *SMapKeyCopy(U8 *key)
{
  I64 n;
  I64 i;
  U8 *copy;
  n = StrLen(key);
  copy = MemAlloc(n + 1);
  if (copy == NULL)
    return NULL;
  for (i = 0; i < n; i++)
    copy[i] = key[i];
  copy[n] = 0;
  return copy;
}

// 1 when the key was new, 0 when an existing value was replaced, -1 when the table
// could not grow or the key could not be copied.
I64 SMapPut(SMap *m, U8 *key, I64 v)
{
  I64 found;
  I64 slot;
  U8 *copy;
  if (m->cap < 1)
    return -1;
  if ((m->len + m->tomb + 1) * 4 >= m->cap * 3) {
    if (!SMapGrow(m))
      return -1;
  }
  slot = SMapSlot(m, key, &found);
  if (slot < 0)
    return -1;
  if (found) {
    m->vals[slot] = v;
    return 0;
  }
  copy = SMapKeyCopy(key);
  if (copy == NULL)
    return -1;
  if (m->state[slot] == 2)
    m->tomb = m->tomb - 1;
  m->keys[slot] = copy;
  m->vals[slot] = v;
  m->state[slot] = 1;
  m->len = m->len + 1;
  return 1;
}

I64 SMapGet(SMap *m, U8 *key, I64 *out)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = SMapSlot(m, key, &found);
  if (slot < 0 || !found)
    return 0;
  *out = m->vals[slot];
  return 1;
}

I64 SMapHas(SMap *m, U8 *key)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = SMapSlot(m, key, &found);
  if (slot < 0)
    return 0;
  return found;
}

I64 SMapDel(SMap *m, U8 *key)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = SMapSlot(m, key, &found);
  if (slot < 0 || !found)
    return 0;
  m->state[slot] = 2;
  m->len = m->len - 1;
  m->tomb = m->tomb + 1;
  return 1;
}

I64 SMapLen(SMap *m)
{
  return m->len;
}

I64 SMapCap(SMap *m)
{
  return m->cap;
}

I64 SMapValueSum(SMap *m)
{
  I64 i;
  I64 sum;
  sum = 0;
  for (i = 0; i < m->cap; i++)
    if (m->state[i] == 1)
      sum = sum + m->vals[i];
  return sum;
}

// The length of every key added up, so a test can see the whole table in one number.
I64 SMapKeyBytes(SMap *m)
{
  I64 i;
  I64 sum;
  sum = 0;
  for (i = 0; i < m->cap; i++)
    if (m->state[i] == 1)
      sum = sum + StrLen(m->keys[i]);
  return sum;
}

U0 SMapClear(SMap *m)
{
  I64 i;
  for (i = 0; i < m->cap; i++)
    m->state[i] = 0;
  m->len = 0;
  m->tomb = 0;
}


// ---- RMap: a map of records, copied by size --------------------------------------
//
// A symbol table does not store an I64, it stores a record: a kind, an address, a name.
// RMap is the table for that. The record size is fixed at init, the values live in one
// byte array, and every put copies `esize` bytes out of the caller's record, so the
// caller's struct can go out of scope the moment the put returns.
class RMap
{
  I64 *keys;
  U8 *vals;
  U8 *state;
  I64 cap;
  I64 len;
  I64 tomb;
  I64 esize;
};

I64 RMapInit(RMap *m, I64 want, I64 esize)
{
  I64 cap;
  cap = MapCapFor(want);
  m->keys = (I64 *)MemAlloc(cap * sizeof(I64));
  m->vals = (U8 *)MemAlloc(cap * esize);
  m->state = (U8 *)MemAlloc(cap);
  m->cap = 0;
  m->len = 0;
  m->tomb = 0;
  m->esize = esize;
  if (esize < 1 || m->keys == NULL || m->vals == NULL || m->state == NULL)
    return 0;
  m->cap = cap;
  return 1;
}

I64 RMapSlot(RMap *m, I64 k, I64 *found)
{
  U64 h;
  I64 mask;
  I64 at;
  I64 i;
  I64 first_tomb;
  if (m->cap < 1) {
    *found = 0;
    return -1;
  }
  mask = m->cap - 1;
  h = MapHash((U64)k);
  at = (I64)(h & (U64)mask);
  first_tomb = -1;
  for (i = 0; i < m->cap; i++) {
    if (m->state[at] == 0) {
      *found = 0;
      if (first_tomb >= 0)
        return first_tomb;
      return at;
    }
    if (m->state[at] == 1 && m->keys[at] == k) {
      *found = 1;
      return at;
    }
    if (m->state[at] == 2 && first_tomb < 0)
      first_tomb = at;
    at = (at + 1) & mask;
  }
  *found = 0;
  return first_tomb;
}

// `esize` bytes from `rec` into slot `slot`. The one place bytes move in this file.
U0 RMapCopyIn(RMap *m, I64 slot, U8 *rec)
{
  I64 i;
  U8 *dst;
  dst = &m->vals[slot * m->esize];
  for (i = 0; i < m->esize; i++)
    dst[i] = rec[i];
}

I64 RMapGrow(RMap *m)
{
  RMap bigger;
  I64 i;
  I64 found;
  I64 slot;
  if (!RMapInit(&bigger, m->cap * 2, m->esize))
    return 0;
  for (i = 0; i < m->cap; i++) {
    if (m->state[i] == 1) {
      slot = RMapSlot(&bigger, m->keys[i], &found);
      bigger.keys[slot] = m->keys[i];
      RMapCopyIn(&bigger, slot, &m->vals[i * m->esize]);
      bigger.state[slot] = 1;
      bigger.len = bigger.len + 1;
    }
  }
  m->keys = bigger.keys;
  m->vals = bigger.vals;
  m->state = bigger.state;
  m->cap = bigger.cap;
  m->len = bigger.len;
  m->tomb = 0;
  return 1;
}

// 1 when the key was new, 0 when an existing record was replaced, -1 when the table
// could not grow.
I64 RMapPut(RMap *m, I64 k, U8 *rec)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return -1;
  if ((m->len + m->tomb + 1) * 4 >= m->cap * 3) {
    if (!RMapGrow(m))
      return -1;
  }
  slot = RMapSlot(m, k, &found);
  if (slot < 0)
    return -1;
  if (found) {
    RMapCopyIn(m, slot, rec);
    return 0;
  }
  if (m->state[slot] == 2)
    m->tomb = m->tomb - 1;
  m->keys[slot] = k;
  RMapCopyIn(m, slot, rec);
  m->state[slot] = 1;
  m->len = m->len + 1;
  return 1;
}

// A pointer to the stored record, which stays valid until the table grows, or NULL.
U8 *RMapGet(RMap *m, I64 k)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return NULL;
  slot = RMapSlot(m, k, &found);
  if (slot < 0 || !found)
    return NULL;
  return &m->vals[slot * m->esize];
}

I64 RMapHas(RMap *m, I64 k)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = RMapSlot(m, k, &found);
  if (slot < 0)
    return 0;
  return found;
}

I64 RMapDel(RMap *m, I64 k)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = RMapSlot(m, k, &found);
  if (slot < 0 || !found)
    return 0;
  m->state[slot] = 2;
  m->len = m->len - 1;
  m->tomb = m->tomb + 1;
  return 1;
}

I64 RMapLen(RMap *m)
{
  return m->len;
}

I64 RMapCap(RMap *m)
{
  return m->cap;
}

I64 RMapSize(RMap *m)
{
  return m->esize;
}


// ---- SMapR: string keys, record values --------------------------------------------
//
// The table a symbol table actually is: a name in, a record out. Keys are interned into
// the arena exactly as SMap does it, and the value is copied by size exactly as RMap
// does it, so the caller's name buffer and record can both be reused the moment the put
// returns.
class SMapR
{
  U8 **keys;
  U8 *vals;
  U8 *state;
  I64 cap;
  I64 len;
  I64 tomb;
  I64 esize;
};

I64 SMapRInit(SMapR *m, I64 want, I64 esize)
{
  I64 cap;
  cap = MapCapFor(want);
  m->keys = (U8 **)MemAlloc(cap * sizeof(U8 *));
  m->vals = (U8 *)MemAlloc(cap * esize);
  m->state = (U8 *)MemAlloc(cap);
  m->cap = 0;
  m->len = 0;
  m->tomb = 0;
  m->esize = esize;
  if (esize < 1 || m->keys == NULL || m->vals == NULL || m->state == NULL)
    return 0;
  m->cap = cap;
  return 1;
}

I64 SMapRSlot(SMapR *m, U8 *key, I64 *found)
{
  U64 h;
  I64 mask;
  I64 at;
  I64 i;
  I64 first_tomb;
  if (m->cap < 1) {
    *found = 0;
    return -1;
  }
  mask = m->cap - 1;
  h = SMapHash(key);
  at = (I64)(h & (U64)mask);
  first_tomb = -1;
  for (i = 0; i < m->cap; i++) {
    if (m->state[at] == 0) {
      *found = 0;
      if (first_tomb >= 0)
        return first_tomb;
      return at;
    }
    if (m->state[at] == 1 && StrCmp(m->keys[at], key) == 0) {
      *found = 1;
      return at;
    }
    if (m->state[at] == 2 && first_tomb < 0)
      first_tomb = at;
    at = (at + 1) & mask;
  }
  *found = 0;
  return first_tomb;
}

U0 SMapRCopyIn(SMapR *m, I64 slot, U8 *rec)
{
  I64 i;
  U8 *dst;
  dst = &m->vals[slot * m->esize];
  for (i = 0; i < m->esize; i++)
    dst[i] = rec[i];
}

I64 SMapRGrow(SMapR *m)
{
  SMapR bigger;
  I64 i;
  I64 found;
  I64 slot;
  if (!SMapRInit(&bigger, m->cap * 2, m->esize))
    return 0;
  for (i = 0; i < m->cap; i++) {
    if (m->state[i] == 1) {
      slot = SMapRSlot(&bigger, m->keys[i], &found);
      bigger.keys[slot] = m->keys[i];
      SMapRCopyIn(&bigger, slot, &m->vals[i * m->esize]);
      bigger.state[slot] = 1;
      bigger.len = bigger.len + 1;
    }
  }
  m->keys = bigger.keys;
  m->vals = bigger.vals;
  m->state = bigger.state;
  m->cap = bigger.cap;
  m->len = bigger.len;
  m->tomb = 0;
  return 1;
}

I64 SMapRPut(SMapR *m, U8 *key, U8 *rec)
{
  I64 found;
  I64 slot;
  U8 *copy;
  if (m->cap < 1)
    return -1;
  if ((m->len + m->tomb + 1) * 4 >= m->cap * 3) {
    if (!SMapRGrow(m))
      return -1;
  }
  slot = SMapRSlot(m, key, &found);
  if (slot < 0)
    return -1;
  if (found) {
    SMapRCopyIn(m, slot, rec);
    return 0;
  }
  copy = SMapKeyCopy(key);
  if (copy == NULL)
    return -1;
  if (m->state[slot] == 2)
    m->tomb = m->tomb - 1;
  m->keys[slot] = copy;
  SMapRCopyIn(m, slot, rec);
  m->state[slot] = 1;
  m->len = m->len + 1;
  return 1;
}

// A pointer to the stored record, or NULL. A grow invalidates it.
U8 *SMapRGet(SMapR *m, U8 *key)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return NULL;
  slot = SMapRSlot(m, key, &found);
  if (slot < 0 || !found)
    return NULL;
  return &m->vals[slot * m->esize];
}

I64 SMapRHas(SMapR *m, U8 *key)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = SMapRSlot(m, key, &found);
  if (slot < 0)
    return 0;
  return found;
}

I64 SMapRDel(SMapR *m, U8 *key)
{
  I64 found;
  I64 slot;
  if (m->cap < 1)
    return 0;
  slot = SMapRSlot(m, key, &found);
  if (slot < 0 || !found)
    return 0;
  m->state[slot] = 2;
  m->len = m->len - 1;
  m->tomb = m->tomb + 1;
  return 1;
}

I64 SMapRLen(SMapR *m)
{
  return m->len;
}

I64 SMapRCap(SMapR *m)
{
  return m->cap;
}

I64 SMapRSize(SMapR *m)
{
  return m->esize;
}

#endif
