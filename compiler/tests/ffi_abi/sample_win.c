#include <stdint.h>
#include <stdlib.h>
#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif
#define FOLD(acc, x) (((acc) * 31 + (x) + 4398046511104LL) % 1000000007LL)

typedef struct {
    int64_t f0;
    void* f1;
    _Bool f2;
} Sh0;
typedef struct {
    int16_t f0;
    int8_t f1;
    uint8_t f2[2];
    _Bool f3;
    uint64_t f4[2];
} Sh1;
typedef struct {
    int64_t f0;
    double f1;
    double f2;
} Sh2;
typedef struct {
    double f0;
} Sh3;
typedef struct {
    Sh3 f0;
    uint16_t f1;
    float f2;
} Sh4;
typedef struct {
    int64_t f0;
} Sh5;
typedef struct {
    Sh4 f0;
    float f1;
    Sh5 f2;
} Sh6;
typedef struct {
    float f0[4];
} Sh7;
typedef struct {
    int8_t f0;
} Sh8;
typedef struct {
    int16_t f0;
    uint64_t f1;
    uint16_t f2;
    int8_t f3[2];
    int8_t f4;
} Sh9;
typedef struct {
    void* f0;
    double f1[2];
    uint64_t f2;
} Sh10;
typedef struct {
    uint64_t f0;
    double f1;
} Sh11;
typedef struct {
    uint16_t f0;
    uint8_t f1;
    int8_t f2;
} Sh12;
typedef struct {
    Sh12 f0;
    uint64_t f1;
} Sh13;
typedef struct {
    int64_t f0;
    int32_t f1;
} Sh14;
typedef struct {
    float f0;
} Sh15;
typedef struct {
    int16_t f0;
    int32_t f1;
} Sh16;
typedef struct {
    float f0[2];
    double f1;
    float f2;
} Sh17;
typedef struct {
    float f0;
    float f1;
} Sh18;
typedef struct {
    Sh18 f0;
} Sh19;
typedef struct {
    int16_t f0;
    int32_t f1;
} Sh20;
typedef struct {
    uint8_t f0[4];
    Sh20 f1;
    _Bool f2;
} Sh21;
typedef struct {
    uint8_t f0;
} Sh22;
typedef struct {
    uint64_t f0;
    void* f1[4];
} Sh23;
typedef struct {
    float f0[3];
} Sh24;
typedef struct {
    float f0;
    double f1;
    int32_t f2;
} Sh25;
typedef struct {
    float f0;
} Sh26;
typedef struct {
    float f0;
    float f1;
    float f2[3];
    float f3;
} Sh27;
typedef struct {
    float f0;
    float f1;
    float f2;
    float f3;
} Sh28;
typedef struct {
    float f0;
    Sh28 f1;
} Sh29;
typedef struct {
    double f0;
    float f1;
    double f2;
    double f3;
    float f4;
} Sh30;
typedef struct {
    uint64_t f0;
    void* f1;
    _Bool f2;
} Sh31;
typedef struct {
    Sh31 f0;
} Sh32;
typedef struct {
    float f0[3];
} Sh33;
typedef struct {
    int64_t f0;
    int64_t f1;
    double f2;
    int64_t f3;
} Sh34;
typedef struct {
    int8_t f0;
} Sh35;
typedef struct {
    float f0;
} Sh36;
typedef struct {
    int32_t f0;
    uint16_t f1;
} Sh37;
typedef struct {
    void* f0;
    uint64_t f1;
    Sh36 f2;
    Sh37 f3;
} Sh38;
typedef struct {
    double f0;
} Sh39;
typedef struct {
    Sh39 f0;
} Sh40;
typedef struct {
    uint64_t f0;
    Sh40 f1;
    int16_t f2;
} Sh41;
typedef struct {
    float f0;
    float f1;
} Sh42;
typedef struct {
    int64_t f0;
    uint32_t f1;
} Sh43;
typedef struct {
    void* f0;
} Sh44;
typedef struct {
    int64_t f0;
} Sh45;
typedef struct {
    uint64_t f0;
} Sh46;
typedef struct {
    float f0;
    float f1;
    Sh46 f2;
} Sh47;
typedef struct {
    Sh45 f0;
    int32_t f1;
    Sh47 f2;
} Sh48;
typedef struct {
    uint64_t f0;
} Sh49;
typedef struct {
    int16_t f0;
    int64_t f1;
    int64_t f2;
} Sh50;
typedef struct {
    uint32_t f0;
    uint64_t f1;
    void* f2;
} Sh51;
typedef struct {
    void* f0;
    void* f1;
} Sh52;
typedef struct {
    float f0;
} Sh53;
typedef struct {
    Sh53 f0;
    uint16_t f1;
} Sh54;
typedef struct {
    float f0;
} Sh55;
typedef struct {
    double f0;
    double f1;
    int64_t f2;
} Sh56;
typedef struct {
    float f0;
    float f1;
    float f2;
} Sh57;
typedef struct {
    uint64_t f0;
    void* f1;
    void* f2;
} Sh58;
typedef struct {
    Sh58 f0;
} Sh59;
typedef struct {
    uint64_t f0;
    _Bool f1;
} Sh60;
typedef struct {
    float f0;
    Sh60 f1;
} Sh61;
typedef struct {
    double f0;
    float f1;
} Sh62;
typedef struct {
    Sh62 f0;
    float f1;
    float f2;
} Sh63;
typedef struct {
    int8_t f0;
    int16_t f1;
} Sh64;
typedef struct {
    Sh64 f0;
    float f1;
    float f2;
} Sh65;

EXPORT int64_t f0(double a0, float a1, double a2, float a3, double a4, float a5, double a6, double a7, double a8, double a9, Sh1 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)(a6 * 4.0));
    acc = FOLD(acc, (int64_t)(a7 * 4.0));
    acc = FOLD(acc, (int64_t)(a8 * 4.0));
    acc = FOLD(acc, (int64_t)(a9 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)s0.f1);
    acc = FOLD(acc, (int64_t)s0.f2[0]);
    acc = FOLD(acc, (int64_t)s0.f2[1]);
    acc = FOLD(acc, (int64_t)s0.f3);
    acc = FOLD(acc, (int64_t)s0.f4[0]);
    acc = FOLD(acc, (int64_t)s0.f4[1]);
    return acc;
}
EXPORT int64_t call_cb0(void *cbp) {
    typedef int64_t (*cbt)(double, float, double, float, double, float, double, double, double, double, Sh1);
    cbt cb = (cbt)cbp;
    Sh1 s0 = {(int16_t)7200, (int8_t)79, {(uint8_t)81, (uint8_t)0}, 0, {(uint64_t)808316543387ULL, (uint64_t)491977060634ULL}};
    return cb(3.0, 1.0f, 0.0, 3.0f, 3.0, 2.0f, 1.0, 0.0, 2.0, 2.0, s0);
}
EXPORT int64_t f1(Sh6 s0, _Bool t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(s0.f0.f0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f0.f1);
    acc = FOLD(acc, (int64_t)(s0.f0.f2 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f1 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f2.f0);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb1(void *cbp) {
    typedef int64_t (*cbt)(Sh6, _Bool);
    cbt cb = (cbt)cbp;
    Sh6 s0 = {{{-557.5}, (uint16_t)0, -753.5f}, -701.5f, {(int64_t)-6LL}};
    return cb(s0, 0);
}
EXPORT Sh7 f2(double a0, double a1, double a2, float a3, float a4, double a5, float a6) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6) % 7);
    Sh7 r;
    r.f0[0] = (float)(888.25f + d);
    r.f0[1] = (float)(720.0f + d);
    r.f0[2] = (float)(-880.75f + d);
    r.f0[3] = (float)(-973.0f + d);
    return r;
}
EXPORT int64_t call_cb2(void *cbp) {
    typedef Sh7 (*cbt)(double, double, double, float, float, double, float);
    cbt cb = (cbt)cbp;
    Sh7 r = cb(0.0, 2.0, 3.0, 3.0f, 0.0f, 2.0, 1.0f);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0[0] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[1] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[2] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[3] * 4.0));
    return acc;
}
EXPORT Sh8 f3(float a0, float a1, double a2, float a3, double a4, float a5, double a6, float a7, float a8, float a9, Sh8 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8 + 10 * (int64_t)a9) % 7);
    Sh8 r;
    r.f0 = (int8_t)(s0.f0 + d);
    return r;
}
EXPORT int64_t call_cb3(void *cbp) {
    typedef Sh8 (*cbt)(float, float, double, float, double, float, double, float, float, float, Sh8);
    cbt cb = (cbt)cbp;
    Sh8 s0 = {(int8_t)30};
    Sh8 r = cb(1.0f, 1.0f, 1.0, 1.0f, 1.0, 3.0f, 1.0, 0.0f, 1.0f, 1.0f, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    return acc;
}
EXPORT int64_t f4(uint8_t a0, float a1, float a2, int64_t a3, float a4, float a5, int32_t a6, float a7, Sh9 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)a6);
    acc = FOLD(acc, (int64_t)(a7 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)s0.f1);
    acc = FOLD(acc, (int64_t)s0.f2);
    acc = FOLD(acc, (int64_t)s0.f3[0]);
    acc = FOLD(acc, (int64_t)s0.f3[1]);
    acc = FOLD(acc, (int64_t)s0.f4);
    return acc;
}
EXPORT int64_t call_cb4(void *cbp) {
    typedef int64_t (*cbt)(uint8_t, float, float, int64_t, float, float, int32_t, float, Sh9);
    cbt cb = (cbt)cbp;
    Sh9 s0 = {(int16_t)32760, (uint64_t)4ULL, (uint16_t)24584, {(int8_t)-128, (int8_t)69}, (int8_t)114};
    return cb((uint8_t)3, 3.0f, 1.0f, (int64_t)2LL, 0.0f, 1.0f, (int32_t)2, 3.0f, s0);
}
EXPORT Sh10 f5(double a0, int8_t a1, double a2, float a3, float a4, int64_t a5, float a6, double a7) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7) % 7);
    Sh10 r;
    r.f0 = (void*)(uintptr_t)5106239136ULL;
    r.f1[0] = (double)(883.5 + d);
    r.f1[1] = (double)(-526.75 + d);
    r.f2 = (uint64_t)((uint64_t)67ULL + d);
    return r;
}
EXPORT int64_t call_cb5(void *cbp) {
    typedef Sh10 (*cbt)(double, int8_t, double, float, float, int64_t, float, double);
    cbt cb = (cbt)cbp;
    Sh10 r = cb(1.0, (int8_t)3, 3.0, 0.0f, 1.0f, (int64_t)3LL, 3.0f, 2.0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(uintptr_t)r.f0);
    acc = FOLD(acc, (int64_t)(r.f1[0] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1[1] * 4.0));
    acc = FOLD(acc, (int64_t)r.f2);
    return acc;
}
EXPORT int64_t f6(int8_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb6(void *cbp) {
    typedef int64_t (*cbt)(int8_t);
    cbt cb = (cbt)cbp;
    return cb((int8_t)-3);
}
EXPORT Sh11 f7(int16_t a0, double a1, float a2, uint8_t a3, double a4, float a5) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5) % 7);
    Sh11 r;
    r.f0 = (uint64_t)((uint64_t)408255970837ULL + d);
    r.f1 = (double)(517.75 + d);
    return r;
}
EXPORT int64_t call_cb7(void *cbp) {
    typedef Sh11 (*cbt)(int16_t, double, float, uint8_t, double, float);
    cbt cb = (cbt)cbp;
    Sh11 r = cb((int16_t)3, 2.0, 2.0f, (uint8_t)3, 1.0, 0.0f);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)(r.f1 * 4.0));
    return acc;
}
EXPORT int64_t f8(Sh13 s0, uint64_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)s0.f0.f0);
    acc = FOLD(acc, (int64_t)s0.f0.f1);
    acc = FOLD(acc, (int64_t)s0.f0.f2);
    acc = FOLD(acc, (int64_t)s0.f1);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb8(void *cbp) {
    typedef int64_t (*cbt)(Sh13, uint64_t);
    cbt cb = (cbt)cbp;
    Sh13 s0 = {{(uint16_t)0, (uint8_t)0, (int8_t)-22}, (uint64_t)1099511627769ULL};
    return cb(s0, (uint64_t)7ULL);
}
EXPORT int64_t f9(int16_t a0, int8_t a1, int8_t a2, uint16_t a3, Sh14 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)s0.f1);
    return acc;
}
EXPORT int64_t call_cb9(void *cbp) {
    typedef int64_t (*cbt)(int16_t, int8_t, int8_t, uint16_t, Sh14);
    cbt cb = (cbt)cbp;
    Sh14 s0 = {(int64_t)1099511627769LL, (int32_t)2147483640};
    return cb((int16_t)1, (int8_t)3, (int8_t)1, (uint16_t)1, s0);
}
EXPORT int64_t f10(int8_t a0, _Bool a1, int16_t a2, uint64_t a3, void* a4, uint8_t a5, double a6, int8_t a7, void* a8, Sh15 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)(uintptr_t)a4);
    acc = FOLD(acc, (int64_t)a5);
    acc = FOLD(acc, (int64_t)(a6 * 4.0));
    acc = FOLD(acc, (int64_t)a7);
    acc = FOLD(acc, (int64_t)(uintptr_t)a8);
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    return acc;
}
EXPORT int64_t call_cb10(void *cbp) {
    typedef int64_t (*cbt)(int8_t, _Bool, int16_t, uint64_t, void*, uint8_t, double, int8_t, void*, Sh15);
    cbt cb = (cbt)cbp;
    Sh15 s0 = {468.0f};
    return cb((int8_t)1, 1, (int16_t)0, (uint64_t)2ULL, (void*)(uintptr_t)0ULL, (uint8_t)1, 1.0, (int8_t)2, (void*)(uintptr_t)0ULL, s0);
}
EXPORT Sh16 f11(uint32_t a0, double a1, uint16_t a2, uint64_t a3, int64_t a4, uint32_t a5, int8_t a6, uint32_t a7, uint8_t a8, void* a9, Sh16 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8 + 10 * ((int64_t)(uintptr_t)a9 / 8)) % 7);
    Sh16 r;
    r.f0 = (int16_t)(s0.f0 + d);
    r.f1 = (int32_t)(s0.f1 + d);
    return r;
}
EXPORT int64_t call_cb11(void *cbp) {
    typedef Sh16 (*cbt)(uint32_t, double, uint16_t, uint64_t, int64_t, uint32_t, int8_t, uint32_t, uint8_t, void*, Sh16);
    cbt cb = (cbt)cbp;
    Sh16 s0 = {(int16_t)32760, (int32_t)-1706788832};
    Sh16 r = cb((uint32_t)2, 0.0, (uint16_t)0, (uint64_t)0ULL, (int64_t)3LL, (uint32_t)3, (int8_t)2, (uint32_t)1, (uint8_t)2, (void*)(uintptr_t)8ULL, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1);
    return acc;
}
EXPORT int64_t f12(float a0, double a1, double a2, float a3, uint16_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb12(void *cbp) {
    typedef int64_t (*cbt)(float, double, double, float, uint16_t);
    cbt cb = (cbt)cbp;
    return cb(3.0f, 1.0, 3.0, 0.0f, (uint16_t)65528);
}
EXPORT Sh21 f13(double a0, double a1, float a2, uint16_t a3, _Bool a4, double a5, double a6, int64_t a7) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7) % 7);
    Sh21 r;
    r.f0[0] = (uint8_t)((uint8_t)15 + d);
    r.f0[1] = (uint8_t)((uint8_t)248 + d);
    r.f0[2] = (uint8_t)((uint8_t)46 + d);
    r.f0[3] = (uint8_t)((uint8_t)179 + d);
    r.f1.f0 = (int16_t)((int16_t)32760 + d);
    r.f1.f1 = (int32_t)((int32_t)85 + d);
    r.f2 = 0;
    return r;
}
EXPORT int64_t call_cb13(void *cbp) {
    typedef Sh21 (*cbt)(double, double, float, uint16_t, _Bool, double, double, int64_t);
    cbt cb = (cbt)cbp;
    Sh21 r = cb(3.0, 3.0, 2.0f, (uint16_t)3, 0, 0.0, 2.0, (int64_t)2LL);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0[0]);
    acc = FOLD(acc, (int64_t)r.f0[1]);
    acc = FOLD(acc, (int64_t)r.f0[2]);
    acc = FOLD(acc, (int64_t)r.f0[3]);
    acc = FOLD(acc, (int64_t)r.f1.f0);
    acc = FOLD(acc, (int64_t)r.f1.f1);
    acc = FOLD(acc, (int64_t)r.f2);
    return acc;
}
EXPORT int64_t f14(uint64_t a0, float a1, void* a2, void* t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(uintptr_t)a2);
    acc = FOLD(acc, (int64_t)(uintptr_t)t);
    return acc;
}
EXPORT int64_t call_cb14(void *cbp) {
    typedef int64_t (*cbt)(uint64_t, float, void*, void*);
    cbt cb = (cbt)cbp;
    return cb((uint64_t)1ULL, 3.0f, (void*)(uintptr_t)24ULL, (void*)(uintptr_t)6178478104ULL);
}
EXPORT int64_t f15(float a0, uint64_t a1, Sh22 s0, Sh23 s1) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)s1.f0);
    acc = FOLD(acc, (int64_t)(uintptr_t)s1.f1[0]);
    acc = FOLD(acc, (int64_t)(uintptr_t)s1.f1[1]);
    acc = FOLD(acc, (int64_t)(uintptr_t)s1.f1[2]);
    acc = FOLD(acc, (int64_t)(uintptr_t)s1.f1[3]);
    return acc;
}
EXPORT int64_t call_cb15(void *cbp) {
    typedef int64_t (*cbt)(float, uint64_t, Sh22, Sh23);
    cbt cb = (cbt)cbp;
    Sh22 s0 = {(uint8_t)18};
    Sh23 s1 = {(uint64_t)0ULL, {(void*)(uintptr_t)1049907520ULL, (void*)(uintptr_t)2213152328ULL, (void*)(uintptr_t)1894356352ULL, (void*)(uintptr_t)8530906064ULL}};
    return cb(1.0f, (uint64_t)2ULL, s0, s1);
}
EXPORT Sh24 f16(uint32_t a0, uint32_t a1, void* a2, uint16_t a3, int16_t a4, uint64_t a5, int32_t a6, _Bool a7) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * ((int64_t)(uintptr_t)a2 / 8) + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7) % 7);
    Sh24 r;
    r.f0[0] = (float)(-433.5f + d);
    r.f0[1] = (float)(-481.5f + d);
    r.f0[2] = (float)(-137.0f + d);
    return r;
}
EXPORT int64_t call_cb16(void *cbp) {
    typedef Sh24 (*cbt)(uint32_t, uint32_t, void*, uint16_t, int16_t, uint64_t, int32_t, _Bool);
    cbt cb = (cbt)cbp;
    Sh24 r = cb((uint32_t)1, (uint32_t)1, (void*)(uintptr_t)0ULL, (uint16_t)1, (int16_t)3, (uint64_t)3ULL, (int32_t)2, 1);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0[0] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[1] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[2] * 4.0));
    return acc;
}
EXPORT int64_t f17(double a0, _Bool a1, float a2, double a3, double a4, Sh26 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    return acc;
}
EXPORT int64_t call_cb17(void *cbp) {
    typedef int64_t (*cbt)(double, _Bool, float, double, double, Sh26);
    cbt cb = (cbt)cbp;
    Sh26 s0 = {-628.25f};
    return cb(2.0, 0, 0.0f, 0.0, 2.0, s0);
}
EXPORT int64_t f18(int32_t a0, uint64_t a1, Sh27 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f2[0] * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f2[1] * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f2[2] * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f3 * 4.0));
    return acc;
}
EXPORT int64_t call_cb18(void *cbp) {
    typedef int64_t (*cbt)(int32_t, uint64_t, Sh27);
    cbt cb = (cbt)cbp;
    Sh27 s0 = {656.25f, 765.0f, {-807.75f, -946.25f, -437.0f}, -114.5f};
    return cb((int32_t)0, (uint64_t)1ULL, s0);
}
EXPORT Sh29 f19(float a0, float a1, float a2, double a3, double a4, double a5, float a6, double a7, double a8, float a9) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8 + 10 * (int64_t)a9) % 7);
    Sh29 r;
    r.f0 = (float)(502.5f + d);
    r.f1.f0 = (float)(87.75f + d);
    r.f1.f1 = (float)(-173.5f + d);
    r.f1.f2 = (float)(-838.25f + d);
    r.f1.f3 = (float)(896.75f + d);
    return r;
}
EXPORT int64_t call_cb19(void *cbp) {
    typedef Sh29 (*cbt)(float, float, float, double, double, double, float, double, double, float);
    cbt cb = (cbt)cbp;
    Sh29 r = cb(3.0f, 2.0f, 2.0f, 2.0, 3.0, 2.0, 3.0f, 0.0, 2.0, 3.0f);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1.f2 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1.f3 * 4.0));
    return acc;
}
EXPORT int64_t f20(uint16_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb20(void *cbp) {
    typedef int64_t (*cbt)(uint16_t);
    cbt cb = (cbt)cbp;
    return cb((uint16_t)25);
}
EXPORT int64_t f21(int32_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb21(void *cbp) {
    typedef int64_t (*cbt)(int32_t);
    cbt cb = (cbt)cbp;
    return cb((int32_t)-1064574891);
}
EXPORT Sh30 f22(double a0, float a1, float a2, uint64_t a3, float a4, float a5, float a6, float a7, double a8, float a9) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8 + 10 * (int64_t)a9) % 7);
    Sh30 r;
    r.f0 = (double)(951.0 + d);
    r.f1 = (float)(551.0f + d);
    r.f2 = (double)(89.25 + d);
    r.f3 = (double)(-9.25 + d);
    r.f4 = (float)(-604.75f + d);
    return r;
}
EXPORT int64_t call_cb22(void *cbp) {
    typedef Sh30 (*cbt)(double, float, float, uint64_t, float, float, float, float, double, float);
    cbt cb = (cbt)cbp;
    Sh30 r = cb(2.0, 3.0f, 1.0f, (uint64_t)1ULL, 0.0f, 3.0f, 1.0f, 3.0f, 1.0, 3.0f);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f2 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f3 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f4 * 4.0));
    return acc;
}
EXPORT Sh32 f23(Sh32 s0) {
    int64_t d = 0;
    Sh32 r;
    r.f0.f0 = (uint64_t)(s0.f0.f0 + d);
    r.f0.f1 = s0.f0.f1;
    r.f0.f2 = s0.f0.f2;
    return r;
}
EXPORT int64_t call_cb23(void *cbp) {
    typedef Sh32 (*cbt)(Sh32);
    cbt cb = (cbt)cbp;
    Sh32 s0 = {{(uint64_t)1099511627769ULL, (void*)(uintptr_t)1182704928ULL, 1}};
    Sh32 r = cb(s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0.f0);
    acc = FOLD(acc, (int64_t)(uintptr_t)r.f0.f1);
    acc = FOLD(acc, (int64_t)r.f0.f2);
    return acc;
}
EXPORT Sh33 f24(int16_t a0, float a1, int8_t a2, uint32_t a3, uint8_t a4, double a5) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5) % 7);
    Sh33 r;
    r.f0[0] = (float)(968.25f + d);
    r.f0[1] = (float)(-276.25f + d);
    r.f0[2] = (float)(535.75f + d);
    return r;
}
EXPORT int64_t call_cb24(void *cbp) {
    typedef Sh33 (*cbt)(int16_t, float, int8_t, uint32_t, uint8_t, double);
    cbt cb = (cbt)cbp;
    Sh33 r = cb((int16_t)1, 1.0f, (int8_t)1, (uint32_t)3, (uint8_t)3, 0.0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0[0] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[1] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[2] * 4.0));
    return acc;
}
EXPORT Sh34 f25(double a0, double a1, double a2, float a3, float a4, double a5, float a6, float a7, Sh34 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7) % 7);
    Sh34 r;
    r.f0 = (int64_t)(s0.f0 + d);
    r.f1 = (int64_t)(s0.f1 + d);
    r.f2 = (double)(s0.f2 + d);
    r.f3 = (int64_t)(s0.f3 + d);
    return r;
}
EXPORT int64_t call_cb25(void *cbp) {
    typedef Sh34 (*cbt)(double, double, double, float, float, double, float, float, Sh34);
    cbt cb = (cbt)cbp;
    Sh34 s0 = {(int64_t)-1099511627776LL, (int64_t)83LL, -296.5, (int64_t)-926937398183LL};
    Sh34 r = cb(3.0, 3.0, 2.0, 0.0f, 0.0f, 0.0, 0.0f, 1.0f, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1);
    acc = FOLD(acc, (int64_t)(r.f2 * 4.0));
    acc = FOLD(acc, (int64_t)r.f3);
    return acc;
}
EXPORT int64_t f26(_Bool a0, _Bool a1, int64_t a2, _Bool a3, uint16_t a4, uint32_t a5, uint8_t a6, uint16_t a7, Sh35 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)a5);
    acc = FOLD(acc, (int64_t)a6);
    acc = FOLD(acc, (int64_t)a7);
    acc = FOLD(acc, (int64_t)s0.f0);
    return acc;
}
EXPORT int64_t call_cb26(void *cbp) {
    typedef int64_t (*cbt)(_Bool, _Bool, int64_t, _Bool, uint16_t, uint32_t, uint8_t, uint16_t, Sh35);
    cbt cb = (cbt)cbp;
    Sh35 s0 = {(int8_t)68};
    return cb(0, 1, (int64_t)3LL, 0, (uint16_t)2, (uint32_t)2, (uint8_t)1, (uint16_t)1, s0);
}
EXPORT Sh38 f27(float a0, double a1) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1) % 7);
    Sh38 r;
    r.f0 = (void*)(uintptr_t)5997460832ULL;
    r.f1 = (uint64_t)((uint64_t)417434185665ULL + d);
    r.f2.f0 = (float)(118.75f + d);
    r.f3.f0 = (int32_t)((int32_t)-789651982 + d);
    r.f3.f1 = (uint16_t)((uint16_t)75 + d);
    return r;
}
EXPORT int64_t call_cb27(void *cbp) {
    typedef Sh38 (*cbt)(float, double);
    cbt cb = (cbt)cbp;
    Sh38 r = cb(3.0f, 2.0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(uintptr_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1);
    acc = FOLD(acc, (int64_t)(r.f2.f0 * 4.0));
    acc = FOLD(acc, (int64_t)r.f3.f0);
    acc = FOLD(acc, (int64_t)r.f3.f1);
    return acc;
}
EXPORT int64_t f28(float a0, float a1, double a2, float a3, Sh41 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)(s0.f1.f0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f2);
    return acc;
}
EXPORT int64_t call_cb28(void *cbp) {
    typedef int64_t (*cbt)(float, float, double, float, Sh41);
    cbt cb = (cbt)cbp;
    Sh41 s0 = {(uint64_t)1099511627769ULL, {{473.75}}, (int16_t)11464};
    return cb(0.0f, 2.0f, 3.0, 3.0f, s0);
}
EXPORT int64_t f29(int8_t a0, uint16_t a1, float a2, _Bool a3, int32_t a4, uint8_t a5, Sh42 s0, double t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)a5);
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(t * 4.0));
    return acc;
}
EXPORT int64_t call_cb29(void *cbp) {
    typedef int64_t (*cbt)(int8_t, uint16_t, float, _Bool, int32_t, uint8_t, Sh42, double);
    cbt cb = (cbt)cbp;
    Sh42 s0 = {917.75f, 110.25f};
    return cb((int8_t)0, (uint16_t)1, 2.0f, 1, (int32_t)3, (uint8_t)0, s0, 971.5);
}
EXPORT Sh43 f30(double a0, float a1, float a2, double a3, double a4, double a5, double a6, Sh43 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6) % 7);
    Sh43 r;
    r.f0 = (int64_t)(s0.f0 + d);
    r.f1 = (uint32_t)(s0.f1 + d);
    return r;
}
EXPORT int64_t call_cb30(void *cbp) {
    typedef Sh43 (*cbt)(double, float, float, double, double, double, double, Sh43);
    cbt cb = (cbt)cbp;
    Sh43 s0 = {(int64_t)983877593284LL, (uint32_t)3};
    Sh43 r = cb(1.0, 2.0f, 1.0f, 3.0, 3.0, 0.0, 3.0, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1);
    return acc;
}
EXPORT Sh44 f31(float a0, float a1, float a2, double a3, float a4, double a5, float a6, double a7, double a8, double a9) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8 + 10 * (int64_t)a9) % 7);
    Sh44 r;
    r.f0 = (void*)(uintptr_t)3217410968ULL;
    return r;
}
EXPORT int64_t call_cb31(void *cbp) {
    typedef Sh44 (*cbt)(float, float, float, double, float, double, float, double, double, double);
    cbt cb = (cbt)cbp;
    Sh44 r = cb(0.0f, 3.0f, 0.0f, 3.0, 2.0f, 2.0, 1.0f, 1.0, 0.0, 3.0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(uintptr_t)r.f0);
    return acc;
}
EXPORT int64_t f32(double a0, double a1, float a2, double a3, double a4, float a5, double a6, Sh48 s0, int8_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)(a6 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f0.f0);
    acc = FOLD(acc, (int64_t)s0.f1);
    acc = FOLD(acc, (int64_t)(s0.f2.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f2.f1 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f2.f2.f0);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb32(void *cbp) {
    typedef int64_t (*cbt)(double, double, float, double, double, float, double, Sh48, int8_t);
    cbt cb = (cbt)cbp;
    Sh48 s0 = {{(int64_t)-459931127799LL}, (int32_t)-1655819166, {-810.25f, -204.0f, {(uint64_t)54871777755ULL}}};
    return cb(2.0, 2.0, 1.0f, 1.0, 3.0, 2.0f, 2.0, s0, (int8_t)63);
}
EXPORT Sh49 f33(Sh49 s0) {
    int64_t d = 0;
    Sh49 r;
    r.f0 = (uint64_t)(s0.f0 + d);
    return r;
}
EXPORT int64_t call_cb33(void *cbp) {
    typedef Sh49 (*cbt)(Sh49);
    cbt cb = (cbt)cbp;
    Sh49 s0 = {(uint64_t)0ULL};
    Sh49 r = cb(s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    return acc;
}
EXPORT Sh50 f34(void* a0, double a1, uint16_t a2, uint8_t a3, _Bool a4, int8_t a5) {
    int64_t d = ((1 * ((int64_t)(uintptr_t)a0 / 8) + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5) % 7);
    Sh50 r;
    r.f0 = (int16_t)((int16_t)32760 + d);
    r.f1 = (int64_t)((int64_t)-52LL + d);
    r.f2 = (int64_t)((int64_t)635017792801LL + d);
    return r;
}
EXPORT int64_t call_cb34(void *cbp) {
    typedef Sh50 (*cbt)(void*, double, uint16_t, uint8_t, _Bool, int8_t);
    cbt cb = (cbt)cbp;
    Sh50 r = cb((void*)(uintptr_t)16ULL, 1.0, (uint16_t)2, (uint8_t)0, 0, (int8_t)2);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1);
    acc = FOLD(acc, (int64_t)r.f2);
    return acc;
}
EXPORT int64_t f35(Sh51 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)s0.f1);
    acc = FOLD(acc, (int64_t)(uintptr_t)s0.f2);
    return acc;
}
EXPORT int64_t call_cb35(void *cbp) {
    typedef int64_t (*cbt)(Sh51);
    cbt cb = (cbt)cbp;
    Sh51 s0 = {(uint32_t)5, (uint64_t)23ULL, (void*)(uintptr_t)6969769960ULL};
    return cb(s0);
}
EXPORT int64_t f36(uint64_t a0, uint16_t a1, int64_t a2, float a3, double a4, float a5, Sh54 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f1);
    return acc;
}
EXPORT int64_t call_cb36(void *cbp) {
    typedef int64_t (*cbt)(uint64_t, uint16_t, int64_t, float, double, float, Sh54);
    cbt cb = (cbt)cbp;
    Sh54 s0 = {{257.5f}, (uint16_t)23};
    return cb((uint64_t)3ULL, (uint16_t)2, (int64_t)3LL, 1.0f, 0.0, 1.0f, s0);
}
EXPORT int64_t f37(double a0, float a1, float a2, float a3, double a4, double a5, uint32_t a6, double a7, double a8, Sh55 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)a6);
    acc = FOLD(acc, (int64_t)(a7 * 4.0));
    acc = FOLD(acc, (int64_t)(a8 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    return acc;
}
EXPORT int64_t call_cb37(void *cbp) {
    typedef int64_t (*cbt)(double, float, float, float, double, double, uint32_t, double, double, Sh55);
    cbt cb = (cbt)cbp;
    Sh55 s0 = {-180.25f};
    return cb(0.0, 3.0f, 1.0f, 3.0f, 3.0, 1.0, (uint32_t)2, 3.0, 2.0, s0);
}
EXPORT int64_t f38(float a0, double a1, double a2, float a3, float a4, float a5, double a6, float a7, Sh63 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)(a6 * 4.0));
    acc = FOLD(acc, (int64_t)(a7 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f0.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f2 * 4.0));
    return acc;
}
EXPORT int64_t call_cb38(void *cbp) {
    typedef int64_t (*cbt)(float, double, double, float, float, float, double, float, Sh63);
    cbt cb = (cbt)cbp;
    Sh63 s0 = {{320.25, -470.25f}, -791.0f, -285.75f};
    return cb(3.0f, 1.0, 3.0, 3.0f, 1.0f, 3.0f, 1.0, 2.0f, s0);
}
EXPORT int64_t f39(float a0, int64_t a1, double a2, double a3, float a4, float a5, double a6, double a7, Sh65 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)(a6 * 4.0));
    acc = FOLD(acc, (int64_t)(a7 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f0.f0);
    acc = FOLD(acc, (int64_t)s0.f0.f1);
    acc = FOLD(acc, (int64_t)(s0.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f2 * 4.0));
    return acc;
}
EXPORT int64_t call_cb39(void *cbp) {
    typedef int64_t (*cbt)(float, int64_t, double, double, float, float, double, double, Sh65);
    cbt cb = (cbt)cbp;
    Sh65 s0 = {{(int8_t)-7, (int16_t)-66}, -385.25f, 851.0f};
    return cb(2.0f, (int64_t)0LL, 3.0, 0.0, 3.0f, 2.0f, 0.0, 3.0, s0);
}
