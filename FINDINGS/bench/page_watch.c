// Microbenchmark for #537: what page-level write tracking of a descriptor heap would cost, the
// way `baremetal_platform::watch` does it (mprotect to read-only, a signal handler that opens the
// faulting page, mprotect again at the next submission).
//
//   clang -O2 FINDINGS/bench/page_watch.c -o <out>/page_watch_native
//   clang -O2 -arch x86_64 FINDINGS/bench/page_watch.c -o <out>/page_watch_x86   (runs under Rosetta)
//
// Synthetic: one thread, nothing else in the process. Arguments: heap MiB (38), pages written
// between two submissions (22: 617 pages a frame over 29 submissions), submissions (2900).
#include <mach/mach_time.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

static size_t page;
static volatile uint64_t faults;

static void on_fault(int sig, siginfo_t *info, void *ctx) {
    (void)sig; (void)ctx;
    uintptr_t at = (uintptr_t)info->si_addr & ~(page - 1);
    mprotect((void *)at, page, PROT_READ | PROT_WRITE);
    faults++;
}

static double ns(uint64_t ticks) {
    static mach_timebase_info_data_t tb;
    if (!tb.denom) mach_timebase_info(&tb);
    return (double)ticks * tb.numer / tb.denom;
}

int main(int argc, char **argv) {
    size_t mib = argc > 1 ? strtoul(argv[1], 0, 10) : 38;
    size_t written = argc > 2 ? strtoul(argv[2], 0, 10) : 22;
    size_t submissions = argc > 3 ? strtoul(argv[3], 0, 10) : 2900;
    page = (size_t)getpagesize();
    size_t len = mib << 20, pages = len / page;
    uint8_t *heap = mmap(0, len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
    if (heap == MAP_FAILED) return 1;
    memset(heap, 1, len); // every page present, as a heap the title has gone round once
    struct sigaction sa = {0};
    sa.sa_sigaction = on_fault;
    sa.sa_flags = SA_SIGINFO;
    sigaction(SIGBUS, &sa, 0);
    sigaction(SIGSEGV, &sa, 0);

    // Reference: the same stores with nothing protected.
    uint64_t t0 = mach_absolute_time();
    size_t at = 0;
    for (size_t s = 0; s < submissions; s++)
        for (size_t p = 0; p < written; p++, at = (at + 1) % pages)
            for (size_t i = 0; i < page; i += 32) ((volatile uint8_t *)heap)[at * page + i] = (uint8_t)s;
    uint64_t plain = mach_absolute_time() - t0;

    // Watched: read-only at each submission (one call over the heap), then the stores.
    uint64_t arm = 0, store = 0;
    at = 0;
    for (size_t s = 0; s < submissions; s++) {
        uint64_t a = mach_absolute_time();
        mprotect(heap, len, PROT_READ);
        uint64_t b = mach_absolute_time();
        for (size_t p = 0; p < written; p++, at = (at + 1) % pages)
            for (size_t i = 0; i < page; i += 32) ((volatile uint8_t *)heap)[at * page + i] = (uint8_t)s;
        uint64_t c = mach_absolute_time();
        arm += b - a;
        store += c - b;
    }
    mprotect(heap, len, PROT_READ | PROT_WRITE);
    double per_fault = (ns(store) - ns(plain)) / (double)faults;
    printf("page %zu bytes, heap %zu MiB, %zu pages written a submission, %zu submissions\n", page, mib, written, submissions);
    printf("faults %llu (%.1f a submission)\n", (unsigned long long)faults, (double)faults / submissions);
    printf("one fault (signal + mprotect of the page): %.2f us\n", per_fault / 1000.0);
    printf("re-arming (mprotect of the whole heap): %.2f us a submission\n", ns(arm) / submissions / 1000.0);
    printf("a frame of 29 submissions and %zu pages: %.2f ms (faults %.2f, re-arming %.2f)\n", 29 * written,
           (29 * written * per_fault + 29 * ns(arm) / submissions) / 1e6, 29 * written * per_fault / 1e6, 29 * ns(arm) / submissions / 1e6);
    return 0;
}
