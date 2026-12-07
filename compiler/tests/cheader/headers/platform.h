/* platform.h: types and branches that depend on the system: `long` and `wchar_t`, and the macros each system defines. */
#include <stdint.h>
#include <stddef.h>
#include <wchar.h>

#if defined(_WIN32)
#define PLATFORM_NAME "windows"
#define PLATFORM_ID 1
typedef unsigned long dword;
#elif defined(__APPLE__)
#define PLATFORM_NAME "macos"
#define PLATFORM_ID 2
typedef unsigned long dword;
#elif defined(__linux__)
#define PLATFORM_NAME "linux"
#define PLATFORM_ID 3
typedef unsigned long dword;
#else
#error unknown system
#endif

#ifdef __LP64__
#define POINTER_BITS 64
#else
#define POINTER_BITS 32
#endif

#define LONG_ONE 1L
#define BIG_DECIMAL 4294967296
#define HEX_AS_UNSIGNED 0xFFFFFFFF
#define SIZE_OF_LONG sizeof(long)
#define SIZE_OF_WCHAR sizeof(wchar_t)

typedef struct platform_record {
    long count;
    unsigned long mask;
    wchar_t wide;
    size_t size;
    dword id;
} platform_record;

long platform_labs(long x);
unsigned long platform_mask(unsigned long m);
wchar_t platform_wide(wchar_t w);
long long platform_ll(long long x);
platform_record platform_make(long count);
int platform_wcslen(const wchar_t *s);
