/* libc_mini.h: a few functions of the C runtime, written as a header (for the test that calls them through the bindings). */
#include <stddef.h>

typedef struct { int quot; int rem; } div_t;
typedef struct { long quot; long rem; } ldiv_t;
typedef int (*compare_fn)(const void *a, const void *b);

#define LIBC_MINI_TAG "libc"

int abs(int x);
long labs(long x);
div_t div(int numer, int denom);
ldiv_t ldiv(long numer, long denom);
size_t strlen(const char *s);
int strcmp(const char *a, const char *b);
int atoi(const char *s);
long strtol(const char *s, char **end, int base);
double sqrt(double x);
double pow(double x, double y);
void qsort(void *base, size_t count, size_t size, compare_fn cmp);
void *bsearch(const void *key, const void *base, size_t count, size_t size, compare_fn cmp);
int sprintf(char *buf, const char *fmt, ...);
