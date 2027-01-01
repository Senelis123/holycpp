// sort.HC - ordering an array of I64, and finding one again once it is ordered.
//
// Two sorts on purpose. Insertion sort is the one to use below about thirty elements,
// where its simple inner loop beats the bookkeeping of anything cleverer; quicksort
// with a median-of-three pivot and an insertion sort for the small end is what runs
// above that. SortSorted is what every test in here leans on: an ordering is easy to
// produce and easy to get wrong, and one pass tells you which happened.
#ifndef HC_SORT_HC
#define HC_SORT_HC

U0 SortSwap(I64 *a, I64 i, I64 j)
{
  I64 t;
  t = a[i];
  a[i] = a[j];
  a[j] = t;
}

U0 SortInsertion(I64 *a, I64 lo, I64 hi)
{
  I64 i;
  I64 j;
  I64 x;
  for (i = lo + 1; i <= hi; i++) {
    x = a[i];
    j = i - 1;
    while (j >= lo && a[j] > x) {
      a[j + 1] = a[j];
      j--;
    }
    a[j + 1] = x;
  }
}

// The pivot: the median of the first, middle and last element, so an already ordered
// array does not produce the worst case. Answers the pivot's value and leaves it at
// `hi`.
I64 SortPivot(I64 *a, I64 lo, I64 hi)
{
  I64 mid;
  mid = lo + (hi - lo) / 2;
  if (a[mid] < a[lo])
    SortSwap(a, mid, lo);
  if (a[hi] < a[lo])
    SortSwap(a, hi, lo);
  if (a[hi] < a[mid])
    SortSwap(a, hi, mid);
  SortSwap(a, mid, hi);
  return a[hi];
}

// Lomuto, on the pivot SortPivot left at `hi`. Answers the pivot's final index.
I64 SortPartition(I64 *a, I64 lo, I64 hi)
{
  I64 pivot;
  I64 i;
  I64 j;
  pivot = SortPivot(a, lo, hi);
  i = lo;
  for (j = lo; j < hi; j++) {
    if (a[j] < pivot) {
      SortSwap(a, i, j);
      i++;
    }
  }
  SortSwap(a, i, hi);
  return i;
}

U0 SortRange(I64 *a, I64 lo, I64 hi)
{
  I64 p;
  if (hi - lo < 1)
    return;
  if (hi - lo < 12) {
    SortInsertion(a, lo, hi);
    return;
  }
  p = SortPartition(a, lo, hi);
  SortRange(a, lo, p - 1);
  SortRange(a, p + 1, hi);
}

U0 SortQuick(I64 *a, I64 n)
{
  if (n < 2)
    return;
  SortRange(a, 0, n - 1);
}

U0 Sort(I64 *a, I64 n)
{
  SortQuick(a, n);
}

// 1 when every element is at least the one before it.
I64 SortSorted(I64 *a, I64 n)
{
  I64 i;
  for (i = 1; i < n; i++)
    if (a[i] < a[i - 1])
      return 0;
  return 1;
}

// Binary search on an ordered array: the index of `key`, or -1. The first of equal
// keys is the one answered, so a caller can walk duplicates from a known place.
I64 SortSearch(I64 *a, I64 n, I64 key)
{
  I64 lo;
  I64 hi;
  I64 mid;
  I64 found;
  lo = 0;
  hi = n - 1;
  found = -1;
  while (lo <= hi) {
    mid = lo + (hi - lo) / 2;
    if (a[mid] == key) {
      found = mid;
      hi = mid - 1;
    } else if (a[mid] < key) {
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return found;
}

// How many elements equal `key`, given an ordered array.
I64 SortCount(I64 *a, I64 n, I64 key)
{
  I64 i;
  I64 c;
  c = 0;
  i = SortSearch(a, n, key);
  if (i < 0)
    return 0;
  while (i < n && a[i] == key) {
    c++;
    i++;
  }
  return c;
}

#endif
