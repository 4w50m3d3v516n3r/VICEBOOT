/* Phase 8: clocks and sleeping. Output is only pass/fail (times differ between runs). */
#include <stdio.h>
#include <time.h>
#include <sys/time.h>

static long long ns(struct timespec t) { return t.tv_sec * 1000000000LL + t.tv_nsec; }

int main(void) {
    struct timespec a, b, r;
    clock_gettime(CLOCK_MONOTONIC, &a);
    struct timespec d = { 0, 100 * 1000 * 1000 };
    nanosleep(&d, 0);
    clock_gettime(CLOCK_MONOTONIC, &b);
    long long slept = ns(b) - ns(a);
    printf("nanosleep 100 ms: %s\n", slept >= 100000000 && slept < 150000000 ? "ok" : "WRONG");
    clock_gettime(CLOCK_REALTIME, &r);
    printf("realtime after 2020: %s\n", r.tv_sec > 1577836800 ? "ok" : "WRONG");
    struct timeval tv;
    gettimeofday(&tv, 0);
    printf("gettimeofday agrees: %s\n", tv.tv_sec - r.tv_sec <= 1 && tv.tv_sec - r.tv_sec >= 0 ? "ok" : "WRONG");
    long long last = 0, back = 0;
    for (int i = 0; i < 100000; i++) {
        clock_gettime(CLOCK_MONOTONIC, &a);
        if (ns(a) < last) back++;
        last = ns(a);
    }
    printf("monotonic never goes back: %s\n", back ? "WRONG" : "ok");
    return 0;
}
