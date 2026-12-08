#include <assert.h>
#include <malloc.h>
#include <stdint.h>
#include <stdlib.h>

__asm__(".section \".custom_section.component-type:reclamation-test\",\"\",@\n"
        ".incbin \"" TEST_COMPONENT_TYPE "\"\n");

#define HOST(name) __attribute__((import_module("$root"), import_name(name)))

HOST("scenario") extern uint32_t scenario(void);
HOST("checkpoint") extern void checkpoint(void);
HOST("free-range") extern void free_range(uint32_t start, uint32_t end);

enum { COALESCE, SHRINK, SMALL_RANGE };

static unsigned char *allocate(size_t size) {
  unsigned char *p = malloc(size);
  assert(p);
  return p;
}

int main(void) {
  unsigned test = scenario();
  int coalescing = test == COALESCE;
  size_t size = coalescing ? 18 * 1024 - 16 : 384 * 1024 + 17;
  if (test == SMALL_RANGE)
    size = 24 * 1024 + 17;
  unsigned char *p = allocate(size);
  if (coalescing) {
    /* Each request makes an 18 KiB dlmalloc chunk. Place the pair so its
       combined interior contains exactly 32 KiB of full 4 KiB pages. */
    uintptr_t offset = (uintptr_t)p % 4096;
    if (offset < 64 || offset > 4096 - 64) {
      allocate(64);
      p = allocate(size);
    }
  }
  unsigned char *adjacent = coalescing ? allocate(size) : NULL;
  unsigned char *guard = allocate(31);
  guard[0] = 0x5a;

  /* The end of the coalesced chunk is the start of the guard's header.
     For a tree chunk, the user pointer is 8 bytes into the 32-byte header. */
  uint32_t end = (uintptr_t)guard - 8;
  uint32_t start = (uintptr_t)p + 24;
  unsigned char *live = NULL;
  switch (test) {
  case COALESCE:
    free(p);
    checkpoint();
    free_range(start, end);
    free(adjacent);
    break;
  case SHRINK:
    p[0] = 0x6b;
    live = realloc(p, 64 * 1024 + 37);
    assert((uintptr_t)live + 24 == start && live[0] == 0x6b);
    free_range((uintptr_t)live + malloc_usable_size(live) - 4 + 32, end);
    break;
  case SMALL_RANGE:
    free_range(start, end);
    free(p);
    break;
  default:
    __builtin_trap();
  }
  checkpoint();
  assert(guard[0] == 0x5a);
  if (live)
    assert(live[0] == 0x6b);
  if (coalescing) {
    /* The coalesced range remains reusable even when discard was declined. */
    unsigned char *again = allocate(34 * 1024);
    assert((uintptr_t)again + 24 == start);
    again[0] = 0x3d;
    assert(again[0] == 0x3d);
  }
  return 0;
}
