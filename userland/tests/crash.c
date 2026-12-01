/* Phase 8: a program that crashes. The kernel must end it (exit status 139 =
 * 128 + SIGSEGV, as a shell reports it) and carry on. */
#include <stdio.h>

int main(void) {
    printf("about to crash\n");
    fflush(stdout);
    volatile int *p = (int *)8;
    *p = 1;
    printf("still alive?!\n");
    return 0;
}
