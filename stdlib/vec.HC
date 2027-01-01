// vec.HC - a growable array of I64.
//
// The first data structure a language needs, and the one that shows whether a heap
// works: push until the capacity runs out, double it, copy, keep going. Growth
// allocates the bigger block from the arena and leaves the old one behind, so a Vec
// that grows k times has spent at most twice the memory it ends up using. MemInit
// reclaims all of it.
#ifndef HC_VEC_HC
#define HC_VEC_HC
#include "mem.HC"

class Vec
{
  I64 *data;
  I64 len;
  I64 cap;
  I64 mark;
};

// A capacity of zero or less starts at four.
U0 VecInit(Vec *v, I64 cap)
{
  if (cap < 4)
    cap = 4;
  v->mark = MemMark();
  v->data = (I64 *)MemAlloc(cap * sizeof(I64));
  v->len = 0;
  v->cap = 0;
  if (v->data)
    v->cap = cap;
}

// Make room for `need` elements. 1 when there is room, 0 when the arena is full.
I64 VecReserve(Vec *v, I64 need)
{
  I64 cap;
  I64 i;
  I64 *grown;
  if (need <= v->cap)
    return 1;
  cap = v->cap;
  if (cap < 4)
    cap = 4;
  while (cap < need)
    cap = cap * 2;
  grown = (I64 *)MemAlloc(cap * sizeof(I64));
  if (grown == NULL)
    return 0;
  for (i = 0; i < v->len; i++)
    grown[i] = v->data[i];
  v->data = grown;
  v->cap = cap;
  return 1;
}

// Append. The new length, or -1 when the arena could not grow the array.
I64 VecPush(Vec *v, I64 x)
{
  if (!VecReserve(v, v->len + 1))
    return -1;
  v->data[v->len] = x;
  v->len = v->len + 1;
  return v->len;
}

// The element at `i`, or 0 when `i` is outside the array; VecIn says which it was.
I64 VecGet(Vec *v, I64 i)
{
  if (i < 0 || i >= v->len)
    return 0;
  return v->data[i];
}

I64 VecIn(Vec *v, I64 i)
{
  if (i < 0 || i >= v->len)
    return 0;
  return 1;
}

// 1 when the slot was written, 0 when `i` is outside the array.
I64 VecSet(Vec *v, I64 i, I64 x)
{
  if (i < 0 || i >= v->len)
    return 0;
  v->data[i] = x;
  return 1;
}

// The last element, dropped from the array, or 0 when the array is empty.
I64 VecPop(Vec *v)
{
  if (v->len < 1)
    return 0;
  v->len = v->len - 1;
  return v->data[v->len];
}

I64 VecLen(Vec *v)
{
  return v->len;
}

I64 VecCap(Vec *v)
{
  return v->cap;
}

// The array itself, for handing to a function that walks I64s.
I64 *VecData(Vec *v)
{
  return v->data;
}

// The length becomes zero. The capacity and the bytes stay, so a reused Vec does not
// allocate again.
U0 VecClear(Vec *v)
{
  v->len = 0;
}

I64 VecSum(Vec *v)
{
  I64 i;
  I64 sum;
  sum = 0;
  for (i = 0; i < v->len; i++)
    sum = sum + v->data[i];
  return sum;
}

// The first index holding `x`, or -1.
I64 VecIndexOf(Vec *v, I64 x)
{
  I64 i;
  for (i = 0; i < v->len; i++)
    if (v->data[i] == x)
      return i;
  return -1;
}

// The array and every block it grew out of go back to the arena in one step. This is
// the arena's kind of free: it is only correct when nothing else was allocated since
// VecInit, which is the rule for everything that allocates from a saved mark.
U0 VecFree(Vec *v)
{
  MemRelease(v->mark);
  v->data = NULL;
  v->len = 0;
  v->cap = 0;
}


// ---- PVec: a growable array of pointers -------------------------------------------
//
// A parser does not collect I64s, it collects children: tokens, statements, expressions.
// PVec is the same array with one word per element holding an address, so a tree node can
// own its child list without a linked list per child.
class PVec
{
  U8 **data;
  I64 len;
  I64 cap;
  I64 mark;
};

U0 PVecInit(PVec *v, I64 cap)
{
  if (cap < 4)
    cap = 4;
  v->mark = MemMark();
  v->data = (U8 **)MemAlloc(cap * sizeof(U8 *));
  v->len = 0;
  v->cap = 0;
  if (v->data)
    v->cap = cap;
}

I64 PVecReserve(PVec *v, I64 need)
{
  I64 cap;
  I64 i;
  U8 **grown;
  if (need <= v->cap)
    return 1;
  cap = v->cap;
  if (cap < 4)
    cap = 4;
  while (cap < need)
    cap = cap * 2;
  grown = (U8 **)MemAlloc(cap * sizeof(U8 *));
  if (grown == NULL)
    return 0;
  for (i = 0; i < v->len; i++)
    grown[i] = v->data[i];
  v->data = grown;
  v->cap = cap;
  return 1;
}

I64 PVecPush(PVec *v, U8 *p)
{
  if (!PVecReserve(v, v->len + 1))
    return -1;
  v->data[v->len] = p;
  v->len = v->len + 1;
  return v->len;
}

// The pointer at `i`, or NULL when `i` is outside the array; PVecIn says which.
U8 *PVecGet(PVec *v, I64 i)
{
  if (i < 0 || i >= v->len)
    return NULL;
  return v->data[i];
}

I64 PVecIn(PVec *v, I64 i)
{
  if (i < 0 || i >= v->len)
    return 0;
  return 1;
}

I64 PVecSet(PVec *v, I64 i, U8 *p)
{
  if (i < 0 || i >= v->len)
    return 0;
  v->data[i] = p;
  return 1;
}

U8 *PVecPop(PVec *v)
{
  if (v->len < 1)
    return NULL;
  v->len = v->len - 1;
  return v->data[v->len];
}

I64 PVecLen(PVec *v)
{
  return v->len;
}

I64 PVecCap(PVec *v)
{
  return v->cap;
}

U8 **PVecData(PVec *v)
{
  return v->data;
}

U0 PVecClear(PVec *v)
{
  v->len = 0;
}

// The array and every block it grew out of, back to the arena at once.
U0 PVecFree(PVec *v)
{
  MemRelease(v->mark);
  v->data = NULL;
  v->len = 0;
  v->cap = 0;
}


// ---- RVec: a growable array of records --------------------------------------------
//
// The array a parser keeps its nodes in: elements are stored inline, `esize` bytes each,
// so a node list is one block instead of one allocation per node. A push copies the
// caller's record in, and Get hands back a pointer into the array, which a grow
// invalidates.
class RVec
{
  U8 *data;
  I64 len;
  I64 cap;
  I64 esize;
  I64 mark;
};

I64 RVecInit(RVec *v, I64 cap, I64 esize)
{
  if (cap < 4)
    cap = 4;
  v->mark = MemMark();
  v->data = MemAlloc(cap * esize);
  v->len = 0;
  v->cap = 0;
  v->esize = esize;
  if (esize < 1 || v->data == NULL)
    return 0;
  v->cap = cap;
  return 1;
}

I64 RVecReserve(RVec *v, I64 need)
{
  I64 cap;
  I64 i;
  U8 *grown;
  if (need <= v->cap)
    return 1;
  cap = v->cap;
  if (cap < 4)
    cap = 4;
  while (cap < need)
    cap = cap * 2;
  grown = MemAlloc(cap * v->esize);
  if (grown == NULL)
    return 0;
  for (i = 0; i < v->len * v->esize; i++)
    grown[i] = v->data[i];
  v->data = grown;
  v->cap = cap;
  return 1;
}

// The new length, or -1 when the arena could not grow the array.
I64 RVecPush(RVec *v, U8 *rec)
{
  I64 i;
  U8 *dst;
  if (!RVecReserve(v, v->len + 1))
    return -1;
  dst = &v->data[v->len * v->esize];
  for (i = 0; i < v->esize; i++)
    dst[i] = rec[i];
  v->len = v->len + 1;
  return v->len;
}

// A pointer to the record at `i`, or NULL when `i` is outside the array.
U8 *RVecGet(RVec *v, I64 i)
{
  if (i < 0 || i >= v->len)
    return NULL;
  return &v->data[i * v->esize];
}

I64 RVecIn(RVec *v, I64 i)
{
  if (i < 0 || i >= v->len)
    return 0;
  return 1;
}

// Copy `rec` over the record at `i`. 1 when it was written.
I64 RVecSet(RVec *v, I64 i, U8 *rec)
{
  I64 j;
  U8 *dst;
  if (i < 0 || i >= v->len)
    return 0;
  dst = &v->data[i * v->esize];
  for (j = 0; j < v->esize; j++)
    dst[j] = rec[j];
  return 1;
}

I64 RVecLen(RVec *v)
{
  return v->len;
}

I64 RVecCap(RVec *v)
{
  return v->cap;
}

I64 RVecSize(RVec *v)
{
  return v->esize;
}

U0 RVecClear(RVec *v)
{
  v->len = 0;
}

U0 RVecFree(RVec *v)
{
  MemRelease(v->mark);
  v->data = NULL;
  v->len = 0;
  v->cap = 0;
}

#endif
