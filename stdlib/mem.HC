// mem.HC - the heap a HolyC++ program starts with.
//
// HolyC never had malloc of its own: TempleOS hands a task a fixed address space and
// the kernel carves it up. The stdlib keeps that shape. One static pool, one bump
// pointer, MemInit gives every byte back, and an allocation that does not fit returns
// NULL and counts itself instead of walking off the end of the pool.
//
// Every other stdlib file allocates through here, which is why the whole library needs
// no host allocator and runs the same on every target the compiler grows.
#ifndef HC_MEM_HC
#define HC_MEM_HC

// 256 KiB is the default heap. A program that needs more edits this one number; the
// pool is a plain global, so it costs image size, not startup time.
#define HC_MEM_POOL 262144
#define HC_MEM_ALIGN 8

U8 hc_mem_pool[HC_MEM_POOL];
I64 hc_mem_used;
I64 hc_mem_peak;
I64 hc_mem_failed;

// Back to empty. Nothing is returned to the host, because nothing was taken from it.
U0 MemInit()
{
  hc_mem_used = 0;
  hc_mem_peak = 0;
  hc_mem_failed = 0;
}

// The alignment MemAlloc keeps, as a number a caller can check itself against.
I64 MemAlign()
{
  return HC_MEM_ALIGN;
}

// `bytes` bytes, aligned to 8, zeroed, or NULL when the pool cannot hold them.
U8 *MemAlloc(I64 bytes)
{
  I64 start;
  I64 i;
  U8 *p;
  if (bytes < 0) {
    hc_mem_failed++;
    return NULL;
  }
  start = hc_mem_used;
  if (start % HC_MEM_ALIGN)
    start = start + (HC_MEM_ALIGN - start % HC_MEM_ALIGN);
  if (start + bytes > HC_MEM_POOL) {
    hc_mem_failed++;
    return NULL;
  }
  hc_mem_used = start + bytes;
  if (hc_mem_used > hc_mem_peak)
    hc_mem_peak = hc_mem_used;
  p = &hc_mem_pool[start];
  for (i = 0; i < bytes; i++)
    p[i] = 0;
  return p;
}

// Bytes handed out so far, padding included.
I64 MemUsed()
{
  return hc_mem_used;
}

I64 MemLeft()
{
  return HC_MEM_POOL - hc_mem_used;
}

I64 MemPeak()
{
  return hc_mem_peak;
}

// How many allocations have failed since MemInit. A caller that would rather check
// afterwards than test every pointer reads this.
I64 MemFailures()
{
  return hc_mem_failed;
}

// A mark is a byte offset into the pool, and MemRelease puts the arena back to one.
// That is how a Vec hands back the blocks it grew out of without a free list: save a
// mark, allocate, and release when the whole structure goes away.
I64 MemMark()
{
  return hc_mem_used;
}

// Everything allocated after `mark` is gone. The peak is history and stays as it was. A
// mark outside the pool is clamped rather than trusted.
U0 MemRelease(I64 mark)
{
  if (mark < 0)
    mark = 0;
  if (mark > hc_mem_used)
    mark = hc_mem_used;
  hc_mem_used = mark;
}


// A scratch region: a pass that builds temporary structures and throws them away says so
// with two calls instead of carrying a mark around. Nesting is one region per variable,
// which is the rule the arena has always had.
class Scratch
{
  I64 mark;
};

U0 ScratchBegin(Scratch *s)
{
  s->mark = MemMark();
}

U0 ScratchEnd(Scratch *s)
{
  MemRelease(s->mark);
}


// A block from the host, for a program that outgrows the pool. This is the one place the
// library leaves itself: the C ABI's malloc and free, declared here and called directly.
// The pool stays the default, because it needs no call, no header and no host.
extern U8 *malloc(I64 bytes);
extern U0 free(U8 *p);

U8 *MemAllocHost(I64 bytes)
{
  if (bytes < 1)
    return NULL;
  return malloc(bytes);
}

// The host block, zeroed. malloc makes no promise about the bytes it hands back, and a
// caller that forgets is the kind of bug that only shows up on someone else's machine.
U8 *MemAllocHostZeroed(I64 bytes)
{
  U8 *p;
  I64 i;
  p = MemAllocHost(bytes);
  if (p == NULL)
    return NULL;
  for (i = 0; i < bytes; i++)
    p[i] = 0;
  return p;
}

U0 MemFreeHost(U8 *p)
{
  if (p)
    free(p);
}

#endif
