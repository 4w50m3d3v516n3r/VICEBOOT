/* Phase 8: the smallest program: stdio, arguments, environment, exit code. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    printf("hello from ring 3\n");
    printf("argc=%d argv0=%s\n", argc, strrchr(argv[0], '/') ? strrchr(argv[0], '/') + 1 : argv[0]);
    const char *t = getenv("VICEBOOT_TEST");
    printf("env VICEBOOT_TEST=%s\n", t ? t : "(unset)");
    fprintf(stderr, "a line on stderr\n");
    fflush(stderr);
    printf("%d %x %s %c %5.2f\n", -42, 0xC64, "fmt", 'x', 3.14159);
    return 3;
}
