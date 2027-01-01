/* The C twin of tests/test_list.HC: malloc'd nodes instead of arena nodes, the same
   operations, the same lines. */
#include <stdio.h>
#include <stdlib.h>

typedef struct Node { long v; struct Node *next; } Node;
typedef struct { Node *head, *tail; long len; } List;

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static void list_init(List *l) { l->head = l->tail = NULL; l->len = 0; }

static long list_push(List *l, long v)
{
  Node *n = malloc(sizeof(Node));
  n->v = v; n->next = NULL;
  if (l->tail) l->tail->next = n; else l->head = n;
  l->tail = n;
  return ++l->len;
}

static long list_push_front(List *l, long v)
{
  Node *n = malloc(sizeof(Node));
  n->v = v; n->next = l->head;
  l->head = n;
  if (!l->tail) l->tail = n;
  return ++l->len;
}

static long list_pop_front(List *l, long *out)
{
  Node *n;
  if (!l->head) return 0;
  n = l->head;
  *out = n->v;
  l->head = n->next;
  if (!l->head) l->tail = NULL;
  l->len--;
  free(n);
  return 1;
}

static long list_pop_back(List *l, long *out)
{
  Node *n;
  if (!l->head) return 0;
  if (l->head == l->tail) {
    *out = l->head->v;
    free(l->head);
    l->head = l->tail = NULL;
    l->len = 0;
    return 1;
  }
  n = l->head;
  while (n->next != l->tail) n = n->next;
  *out = l->tail->v;
  free(l->tail);
  n->next = NULL;
  l->tail = n;
  l->len--;
  return 1;
}

static long list_at(List *l, long i)
{
  Node *n;
  long at;
  if (i < 0 || i >= l->len) return 0;
  n = l->head;
  for (at = 0; at < i; at++) n = n->next;
  return n->v;
}

static long list_in(List *l, long i) { return !(i < 0 || i >= l->len); }

static long list_index_of(List *l, long v)
{
  Node *n;
  long at = 0;
  for (n = l->head; n; n = n->next, at++) if (n->v == v) return at;
  return -1;
}

static long list_sum(List *l)
{
  Node *n;
  long s = 0;
  for (n = l->head; n; n = n->next) s += n->v;
  return s;
}

static void list_reverse(List *l)
{
  Node *prev = NULL, *n = l->head, *next;
  l->tail = l->head;
  while (n) { next = n->next; n->next = prev; prev = n; n = next; }
  l->head = prev;
}

static void list_clear(List *l)
{
  Node *n = l->head, *next;
  while (n) { next = n->next; free(n); n = next; }
  l->head = l->tail = NULL;
  l->len = 0;
}

int main(void)
{
  List l;
  long i, out, sum;

  list_init(&l);
  for (i = 0; i < 100; i++) list_push(&l, i);
  printf("len %ld\n", l.len);
  printf("sum %ld\n", list_sum(&l));
  printf("first %ld\n", list_at(&l, 0));
  printf("last %ld\n", list_at(&l, 99));
  printf("at50 %ld\n", list_at(&l, 50));
  printf("oob %ld\n", list_in(&l, 100));
  printf("oob_value %ld\n", list_at(&l, 100));
  printf("idx %ld\n", list_index_of(&l, 42));
  printf("idx_missing %ld\n", list_index_of(&l, 4242));
  for (i = 0; i < 10; i++) list_push_front(&l, 1000 + i);
  printf("len2 %ld\n", l.len);
  printf("first2 %ld\n", list_at(&l, 0));
  sum = 0;
  for (i = 0; i < 10; i++) if (list_pop_front(&l, &out)) sum += out;
  printf("popped_front %ld\n", sum);
  printf("len3 %ld\n", l.len);
  printf("first3 %ld\n", list_at(&l, 0));
  sum = 0;
  for (i = 0; i < 5; i++) if (list_pop_back(&l, &out)) sum += out;
  printf("popped_back %ld\n", sum);
  printf("len4 %ld\n", l.len);
  printf("last4 %ld\n", list_at(&l, l.len - 1));
  printf("sum4 %ld\n", list_sum(&l));
  list_reverse(&l);
  printf("rev_first %ld\n", list_at(&l, 0));
  printf("rev_last %ld\n", list_at(&l, l.len - 1));
  printf("rev_sum %ld\n", list_sum(&l));
  printf("rev_len %ld\n", l.len);
  printf("empty_pop %ld\n", list_pop_front(&l, &out));
  list_clear(&l);
  printf("len_clear %ld\n", l.len);
  check(l.len == 0, 1);
  return fails ? 1 : 42;
}
