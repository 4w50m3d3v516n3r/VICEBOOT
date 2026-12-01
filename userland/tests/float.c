/* Phase 8: floating point (SSE in ring 3), libm, printf/strtod formatting. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    volatile double x = 0.1, y = 0.2;
    printf("0.1+0.2 = %.17g\n", x + y);
    printf("sqrt(2) = %.15f\n", sqrt(2.0));
    printf("sin(1) = %.15f cos(1) = %.15f\n", sin(1.0), cos(1.0));
    printf("exp(1) = %.15f log(10) = %.15f\n", exp(1.0), log(10.0));
    printf("pow(2, 0.5) = %.15f atan2(1, 2) = %.15f\n", pow(2.0, 0.5), atan2(1.0, 2.0));
    printf("%e %g %g %a\n", 6.02214076e23, 1e-5, 123456789.0, 1.0);
    printf("strtod: %.10f %.10f\n", strtod("3.14159265358979", 0), strtod("-1.5e-3", 0));
    printf("inf=%f nan=%f -0=%g\n", INFINITY, NAN, -0.0);
    volatile float f = 1.0f / 3.0f;
    printf("float 1/3 = %.9g\n", (double)f);
    long double ld = 1.0L / 3.0L;
    printf("long double 1/3 = %.19Lg\n", ld);
    /* A loop the compiler keeps in SSE registers. */
    double acc = 0;
    for (int i = 1; i <= 1000000; i++) acc += 1.0 / ((double)i * i);
    printf("sum 1/n^2 = %.12f (pi^2/6 = %.12f)\n", acc, M_PI * M_PI / 6);
    printf("lround(2.5)=%ld floor(-1.5)=%g fmod(10,3)=%g\n", lround(2.5), floor(-1.5), fmod(10, 3));
    return 0;
}
