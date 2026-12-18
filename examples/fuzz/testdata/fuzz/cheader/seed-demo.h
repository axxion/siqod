/* demo.h: a small library written for the tests of `siq bind`: one of each construct the reader writes. */
#ifndef DEMO_H
#define DEMO_H
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

#define DEMO_VERSION "1.2.3"
#define DEMO_MAJOR 1
#define DEMO_FLAG_A (1 << 0)
#define DEMO_FLAG_B (1u << 31)
#define DEMO_MASK (DEMO_FLAG_A | 0x10)
#define DEMO_BIG 0xFFFFFFFFFFFFFFFFULL
#define DEMO_HUGE 12345678901LL
#define DEMO_NEG (-5)
#define DEMO_PI 3.14159
#define DEMO_HALF .5f
#define DEMO_CHAR 'a'
#define DEMO_SIZE sizeof(int32_t)
#define DEMO_GREETING "hello, " "{world}\n"
#define DEMO_MAX(a, b) ((a) > (b) ? (a) : (b))

#ifdef __cplusplus
extern "C" {
#endif

typedef struct demo_ctx demo_ctx;
typedef struct demo_point { int x, y; } demo_point;
typedef enum { DEMO_RED, DEMO_GREEN = 5, DEMO_BLUE } demo_color;
typedef int (*demo_cb)(void *user, const char *msg);
typedef union { float f; uint32_t u; } demo_bits;

struct demo_rect {
    demo_point a, b;
    double scale;
    char name[16];
    int grid[2][3];
    demo_cb on_change;
    struct demo_rect *next;
    demo_color color;
    bool visible;
    demo_bits bits;
};

demo_ctx *demo_open(const char *path, int flags);
void demo_close(demo_ctx *ctx);
int demo_set_cb(demo_ctx *ctx, demo_cb cb, void *user);
demo_point demo_mid(demo_point a, demo_point b);
size_t demo_read(demo_ctx *ctx, void *buf, size_t n);
int demo_printf(demo_ctx *ctx, const char *fmt, ...);
int demo_type(int type, int in);
double demo_scale(const struct demo_rect *r, float k, unsigned char c, long long big);
uint64_t demo_hash(const uint8_t *data, size_t len);
int demo_args(int argc, char **argv, const char *const *names);
void demo_names(demo_color c, enum demo_mode m);

enum demo_mode { DEMO_FAST, DEMO_SAFE = DEMO_FAST + 2 };

#ifdef __cplusplus
}
#endif
#endif
