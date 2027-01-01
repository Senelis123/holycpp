/* The C twin of tests/test_pvec.HC: an array of pointers grown with realloc, holding
   malloc'd records instead of arena records. */
#include <stdio.h>
#include <stdlib.h>

typedef struct { long id, value; } Item;
typedef struct { Item **data; long len, cap; } PVec;

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static void pvec_init(PVec *v, long cap)
{
  if (cap < 4) cap = 4;
  v->data = malloc((size_t)cap * sizeof(Item *));
  v->len = 0;
  v->cap = cap;
}

static long pvec_push(PVec *v, Item *p)
{
  if (v->len == v->cap) {
    v->cap *= 2;
    v->data = realloc(v->data, (size_t)v->cap * sizeof(Item *));
  }
  v->data[v->len++] = p;
  return v->len;
}

static Item *pvec_get(PVec *v, long i) { return (i < 0 || i >= v->len) ? NULL : v->data[i]; }
static long pvec_in(PVec *v, long i) { return !(i < 0 || i >= v->len); }
static long pvec_set(PVec *v, long i, Item *p)
{
  if (i < 0 || i >= v->len) return 0;
  v->data[i] = p;
  return 1;
}
static Item *pvec_pop(PVec *v) { return v->len < 1 ? NULL : v->data[--v->len]; }

int main(void)
{
  PVec kids;
  Item *items[64], *p, *back;
  long i, sum, popped;

  pvec_init(&kids, 4);
  for (i = 0; i < 50; i++) {
    items[i] = malloc(sizeof(Item));
    items[i]->id = i;
    items[i]->value = i * 3;
    if (pvec_push(&kids, items[i]) != i + 1) return 2;
  }
  printf("len %ld\n", kids.len);
  printf("cap %ld\n", kids.cap);
  sum = 0;
  for (i = 0; i < kids.len; i++) {
    p = pvec_get(&kids, i);
    sum += p->value;
  }
  printf("sum %ld\n", sum);
  back = pvec_get(&kids, 0);
  printf("first %ld %ld\n", back->id, back->value);
  back = pvec_get(&kids, 49);
  printf("last %ld %ld\n", back->id, back->value);
  printf("oob %ld\n", pvec_in(&kids, 50));
  printf("oob_ptr %ld\n", pvec_get(&kids, 50) == NULL);
  p = malloc(sizeof(Item));
  p->id = 99;
  p->value = 1000;
  printf("set %ld\n", pvec_set(&kids, 10, p));
  back = pvec_get(&kids, 10);
  printf("at10 %ld %ld\n", back->id, back->value);
  popped = 0;
  for (i = 0; i < 3; i++) {
    p = pvec_pop(&kids);
    if (p) popped += p->value;
  }
  printf("popped %ld\n", popped);
  printf("len2 %ld\n", kids.len);
  printf("last2 %ld\n", pvec_get(&kids, kids.len - 1)->id);
  kids.len = 0;
  printf("len3 %ld\n", kids.len);
  printf("cap3 %ld\n", kids.cap);
  check(kids.len == 0, 1);
  free(kids.data);
  kids.data = NULL;
  check(kids.data == NULL, 2);
  return fails ? 1 : 42;
}
