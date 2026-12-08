/* Included by malloc.c after dlmalloc's internal types. */
#include <stdbool.h>
#include <stdint.h>

__asm__(".section \".custom_section.component-type:page-reclamation\",\"\",@\n"
        ".incbin \"" WASI_PAGE_RECLAMATION_METADATA "\"\n");

#define RECLAMATION_IMPORT(name)                                               \
  __attribute__((import_module("wasi-libc:allocator/page-reclamation@0.1.0"),  \
                 import_name(name)))

RECLAMATION_IMPORT("page-size")
extern uint32_t __wasilibc_host_discard_page_size(void);
RECLAMATION_IMPORT("discard-pages")
extern bool __wasilibc_host_discard_pages(uint32_t offset, uint32_t length);

#undef RECLAMATION_IMPORT

#define MIN_DISCARD_BYTES (32 * 1024)

/* Zero means the runner has no supported discard page size. */
static uint32_t discard_page_size;

static void init_page_reclamation(void) {
  discard_page_size = __wasilibc_host_discard_page_size();
}

/* Called after coalescing, with the allocator still protected from reuse.
   The synchronous import must return before any guest code can reenter. */
static void reclaim_free_chunk(mstate m, mchunkptr p, size_t size) {
  if (discard_page_size == 0 || size < MIN_DISCARD_BYTES ||
      size < discard_page_size)
    return;
  size_t header_size = offsetof(mchunk, fd);
  if (p != m->top && p != m->dv)
    header_size = is_small(size) ? sizeof(mchunk) : sizeof(tchunk);
  uint64_t start = (uint64_t)(uintptr_t)p + header_size;
  /* The footer (next->prev_foot) and the top foot are outside this end. */
  uint64_t end = (uint64_t)(uintptr_t)p + size;
  start =
      (start + discard_page_size - 1) / discard_page_size * discard_page_size;
  end -= end % discard_page_size;
  if (end >= start + MIN_DISCARD_BYTES)
    (void)__wasilibc_host_discard_pages((uint32_t)start,
                                        (uint32_t)(end - start));
}
