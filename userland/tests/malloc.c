/* Phase 8: heap stress (brk and mmap paths of musl's malloc), with checks. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint32_t rng = 12345;
static uint32_t next(void) { rng ^= rng << 13; rng ^= rng >> 17; rng ^= rng << 5; return rng; }

#define SLOTS 512
static unsigned char *p[SLOTS];
static size_t sz[SLOTS];

static void fill(int i) { for (size_t k = 0; k < sz[i]; k++) p[i][k] = (unsigned char)(i * 31 + k); }
static int check(int i) {
    for (size_t k = 0; k < sz[i]; k++) if (p[i][k] != (unsigned char)(i * 31 + k)) return 0;
    return 1;
}

int main(void) {
    int bad = 0;
    for (int round = 0; round < 20000; round++) {
        int i = next() % SLOTS;
        if (p[i]) {
            if (!check(i)) bad++;
            if (next() % 3 == 0) {
                size_t ns = 1 + next() % 5000;
                unsigned char *q = realloc(p[i], ns);
                if (!q) { printf("realloc failed\n"); return 1; }
                size_t keep = ns < sz[i] ? ns : sz[i];
                for (size_t k = 0; k < keep; k++) if (q[k] != (unsigned char)(i * 31 + k)) { bad++; break; }
                p[i] = q;
                sz[i] = ns;
                fill(i);
            } else {
                free(p[i]);
                p[i] = 0;
            }
        } else {
            sz[i] = 1 + (next() % 8 == 0 ? next() % 300000 : next() % 2000);
            p[i] = malloc(sz[i]);
            if (!p[i]) { printf("malloc %zu failed\n", sz[i]); return 1; }
            fill(i);
        }
    }
    for (int i = 0; i < SLOTS; i++) if (p[i]) { if (!check(i)) bad++; free(p[i]); }
    /* calloc must be zeroed, also when it reuses freed memory. */
    for (int r = 0; r < 100; r++) {
        unsigned char *a = malloc(4096); memset(a, 0xAA, 4096); free(a);
        unsigned char *c = calloc(1, 4096);
        for (int k = 0; k < 4096; k++) if (c[k]) { bad++; break; }
        free(c);
    }
    /* One big block: 64 MiB, touched page by page. */
    size_t big = 64u << 20;
    unsigned char *b = malloc(big);
    if (!b) { printf("64 MiB malloc failed\n"); return 1; }
    for (size_t k = 0; k < big; k += 4096) b[k] = (unsigned char)(k >> 12);
    for (size_t k = 0; k < big; k += 4096) if (b[k] != (unsigned char)(k >> 12)) { bad++; break; }
    free(b);
    printf("malloc stress: %s (%d corrupted blocks)\n", bad ? "FAILED" : "ok", bad);
    return bad != 0;
}
