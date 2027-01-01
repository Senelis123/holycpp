/* The C twin of tests/test_rvec.HC: an array of records grown with realloc, records
   stored inline the way C stores them. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { long kind, value; } Node;
typedef struct { Node *data; long len, cap; } RVec;

static int fails;
static void check(long ok, long id) { if (!ok) { fails++; printf("FAIL %ld\n", id); } }

static void rvec_init(RVec *v, long cap)
{
  if (cap < 4) cap = 4;
  v->data = malloc((size_t)cap * sizeof(Node));
  v->len = 0;
  v->cap = cap;
}

static long rvec_push(RVec *v, const Node *rec)
{
  if (v->len == v->cap) {
    v->cap *= 2;
    v->data = realloc(v->data, (size_t)v->cap * sizeof(Node));
  }
  v->data[v->len++] = *rec;
  return v->len;
}

static Node *rvec_get(RVec *v, long i) { return (i < 0 || i >= v->len) ? NULL : &v->data[i]; }
static long rvec_in(RVec *v, long i) { return !(i < 0 || i >= v->len); }
static long rvec_set(RVec *v, long i, const Node *rec)
{
  if (i < 0 || i >= v->len) return 0;
  v->data[i] = *rec;
  return 1;
}

int main(void)
{
  RVec nodes;
  Node n, *back;
  long i, sum, kinds;

  rvec_init(&nodes, 4);
  printf("esize %ld\n", (long)sizeof(Node));
  for (i = 0; i < 100; i++) {
    n.kind = i % 3;
    n.value = i * i % 1000;
    if (rvec_push(&nodes, &n) != i + 1) return 2;
  }
  printf("len %ld\n", nodes.len);
  printf("cap %ld\n", nodes.cap);
  sum = 0;
  for (i = 0; i < nodes.len; i++) {
    back = rvec_get(&nodes, i);
    sum += back->value;
  }
  printf("sum %ld\n", sum);
  back = rvec_get(&nodes, 0);
  printf("first %ld %ld\n", back->kind, back->value);
  back = rvec_get(&nodes, 99);
  printf("last %ld %ld\n", back->kind, back->value);
  printf("oob %ld\n", rvec_in(&nodes, 100));
  printf("oob_ptr %ld\n", rvec_get(&nodes, 100) == NULL);
  n.kind = 7;
  n.value = 12345;
  printf("set %ld\n", rvec_set(&nodes, 50, &n));
  back = rvec_get(&nodes, 50);
  printf("at50 %ld %ld\n", back->kind, back->value);
  kinds = 0;
  for (i = 0; i < nodes.len; i++) {
    back = rvec_get(&nodes, i);
    if (back->kind == 2) kinds++;
  }
  printf("kinds2 %ld\n", kinds);
  nodes.len = 0;
  printf("len2 %ld\n", nodes.len);
  printf("cap2 %ld\n", nodes.cap);
  free(nodes.data);
  check(nodes.len == 0, 1);
  return fails ? 1 : 42;
}
