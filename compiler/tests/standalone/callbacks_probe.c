/* A C library that calls back (5.6c4): user data, floats, narrow integers, the most registers a callback can have, a
   callback that calls C again, and a function pointer returned to Siqod. Built by the C compiler of the host
   (`cc -shared -fPIC`) and loaded with LD_PRELOAD; `callbacks_probe.sq` is the program that uses it. */
#include <stdint.h>

typedef int64_t (*sum_cb)(void *user, int64_t i, double x);
int64_t cb_sum(sum_cb cb, void *user, int64_t n) {
    int64_t t = 0;
    for (int64_t i = 0; i < n; i++) t += cb(user, i, (double)i * 0.5);
    return t;
}

typedef double (*float_cb)(float, double, int8_t, uint16_t, int64_t);
double cb_floats(float_cb cb) {
    return cb(1.5f, 2.25, -3, 40000, 5) + cb(0.0f, 0.0, 127, 1, -1);
}

typedef void (*each_cb)(int32_t);
void cb_each(each_cb cb, int32_t n) {
    for (int32_t i = 0; i < n; i++) cb(i * i);
}

typedef int64_t (*wide_cb)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, double, double, double, double, double, double, double, double);
int64_t cb_wide(wide_cb cb) {
    return cb(1, 2, 3, 4, 5, 6, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0);
}

typedef int64_t (*one_cb)(int64_t);
int64_t cb_twice(one_cb cb, int64_t x) {
    return cb(cb(x));
}

static int64_t triple(int64_t x) { return 3 * x; }
one_cb cb_triple(void) { return triple; }

/* The registers that C keeps across a call are still there after a callback. */
int64_t cb_keeps(one_cb cb, int64_t x) {
    volatile int64_t a = x + 1, b = x + 2, c = x + 3, d = x + 4, e = x + 5;
    int64_t r = cb(x);
    return r + a + b + c + d + e;
}

/* Single-precision floats cross as singles. */
typedef float (*f32_cb)(float, float);
float cb_f32(f32_cb cb, float x) { return cb(x, 0.25f) + 1.0f; }
float c_half(float x) { return x * 0.5f; }
