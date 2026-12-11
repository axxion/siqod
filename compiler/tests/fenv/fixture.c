/* A library that leaves the rounding mode upward, as a driver or a fast-math library may leave its own environment. */
#include <fenv.h>

typedef double (*callback)(double);

double with_upward(callback f, double x) {
    fesetround(FE_UPWARD);
    return f(x);
}
