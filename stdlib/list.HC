// list.HC - a linked list and the queue built from it.
//
// TempleOS code is full of these: a node, a next pointer, and a head that owns the
// chain. The nodes come from the arena, so the list is contiguous in practice and
// needs no free at the end - MemInit is the free.
#ifndef HC_LIST_HC
#define HC_LIST_HC
#include "mem.HC"

class ListNode
{
  I64 v;
  ListNode *next;
};

class List
{
  ListNode *head;
  ListNode *tail;
  I64 len;
};

U0 ListInit(List *l)
{
  l->head = NULL;
  l->tail = NULL;
  l->len = 0;
}

ListNode *ListNew(I64 v)
{
  ListNode *n;
  n = (ListNode *)MemAlloc(sizeof(ListNode));
  if (n == NULL)
    return NULL;
  n->v = v;
  n->next = NULL;
  return n;
}

// Append. The new length, or -1 when the arena is full.
I64 ListPush(List *l, I64 v)
{
  ListNode *n;
  n = ListNew(v);
  if (n == NULL)
    return -1;
  if (l->tail)
    l->tail->next = n;
  else
    l->head = n;
  l->tail = n;
  l->len = l->len + 1;
  return l->len;
}

// Prepend. The new length, or -1 when the arena is full.
I64 ListPushFront(List *l, I64 v)
{
  ListNode *n;
  n = ListNew(v);
  if (n == NULL)
    return -1;
  n->next = l->head;
  l->head = n;
  if (l->tail == NULL)
    l->tail = n;
  l->len = l->len + 1;
  return l->len;
}

// The first element, removed. 1 when there was one.
I64 ListPopFront(List *l, I64 *out)
{
  ListNode *n;
  if (l->head == NULL)
    return 0;
  n = l->head;
  *out = n->v;
  l->head = n->next;
  if (l->head == NULL)
    l->tail = NULL;
  l->len = l->len - 1;
  return 1;
}

// The last element, removed. 1 when there was one; this one walks the chain.
I64 ListPopBack(List *l, I64 *out)
{
  ListNode *n;
  if (l->head == NULL)
    return 0;
  if (l->head == l->tail) {
    *out = l->head->v;
    l->head = NULL;
    l->tail = NULL;
    l->len = 0;
    return 1;
  }
  n = l->head;
  while (n->next != l->tail)
    n = n->next;
  *out = l->tail->v;
  n->next = NULL;
  l->tail = n;
  l->len = l->len - 1;
  return 1;
}

I64 ListLen(List *l)
{
  return l->len;
}

// The element at `i`, or 0 when `i` is outside the list; ListIn says which.
I64 ListAt(List *l, I64 i)
{
  ListNode *n;
  I64 at;
  if (i < 0 || i >= l->len)
    return 0;
  n = l->head;
  at = 0;
  while (at < i) {
    n = n->next;
    at++;
  }
  return n->v;
}

I64 ListIn(List *l, I64 i)
{
  if (i < 0 || i >= l->len)
    return 0;
  return 1;
}

// The first index holding `v`, or -1.
I64 ListIndexOf(List *l, I64 v)
{
  ListNode *n;
  I64 at;
  n = l->head;
  at = 0;
  while (n) {
    if (n->v == v)
      return at;
    n = n->next;
    at++;
  }
  return -1;
}

I64 ListSum(List *l)
{
  ListNode *n;
  I64 sum;
  sum = 0;
  n = l->head;
  while (n) {
    sum = sum + n->v;
    n = n->next;
  }
  return sum;
}

// The chain turned round, in place: three pointers, no allocation.
U0 ListReverse(List *l)
{
  ListNode *prev;
  ListNode *n;
  ListNode *next;
  prev = NULL;
  n = l->head;
  l->tail = l->head;
  while (n) {
    next = n->next;
    n->next = prev;
    prev = n;
    n = next;
  }
  l->head = prev;
}

// The list emptied without walking it: the chain is handed back to the arena, which
// only remembers the top. A caller that wants the bytes back calls MemInit.
U0 ListClear(List *l)
{
  l->head = NULL;
  l->tail = NULL;
  l->len = 0;
}

#endif
