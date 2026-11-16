#include <stdint.h>
#include <stdlib.h>
#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif
#define FOLD(acc, x) (((acc) * 31 + (x) + 4398046511104LL) % 1000000007LL)

typedef struct {
    float f0;
    double f1;
    double f2;
} Sh0;
typedef struct {
    uint16_t f0[3];
    int64_t f1;
} Sh1;
typedef struct {
    _Bool f0;
} Sh2;
typedef struct {
    Sh1 f0;
    Sh2 f1;
} Sh3;
typedef struct {
    int64_t f0;
} Sh4;
typedef struct {
    float f0;
    float f1;
    float f2;
} Sh5;
typedef struct {
    Sh5 f0;
    float f1;
} Sh6;
typedef struct {
    int64_t f0;
} Sh7;
typedef struct {
    _Bool f0;
} Sh8;
typedef struct {
    int32_t f0;
    Sh7 f1;
    Sh8 f2;
} Sh9;
typedef struct {
    uint32_t f0;
} Sh10;
typedef struct {
    int64_t f0;
} Sh11;
typedef struct {
    float f0;
    float f1;
} Sh12;
typedef struct {
    float f0[4];
    uint32_t f1;
} Sh13;
typedef struct {
    void* f0;
} Sh14;
typedef struct {
    double f0;
    float f1;
    float f2;
    float f3;
    float f4;
} Sh15;
typedef struct {
    double f0;
} Sh16;
typedef struct {
    float f0[4];
    double f1;
} Sh17;
typedef struct {
    double f0;
    double f1;
    double f2;
} Sh18;
typedef struct {
    float f0[2];
} Sh19;
typedef struct {
    int32_t f0;
    Sh19 f1;
    _Bool f2;
} Sh20;
typedef struct {
    double f0;
} Sh21;
typedef struct {
    uint64_t f0;
    uint64_t f1;
} Sh22;
typedef struct {
    uint8_t f0;
} Sh23;
typedef struct {
    double f0;
    float f1;
    Sh23 f2;
    float f3;
} Sh24;
typedef struct {
    uint8_t f0[4];
} Sh25;
typedef struct {
    float f0;
} Sh26;
typedef struct {
    float f0;
    float f1;
    float f2;
    float f3;
} Sh27;
typedef struct {
    int8_t f0;
    Sh27 f1;
} Sh28;
typedef struct {
    float f0;
    float f1;
    float f2;
    Sh28 f3;
} Sh29;
typedef struct {
    uint64_t f0;
} Sh30;
typedef struct {
    int32_t f0[3];
    uint64_t f1;
} Sh31;
typedef struct {
    float f0;
    Sh31 f1;
} Sh32;
typedef struct {
    float f0;
    void* f1;
} Sh33;
typedef struct {
    int16_t f0;
    void* f1;
    int8_t f2;
} Sh34;
typedef struct {
    Sh34 f0;
} Sh35;
typedef struct {
    int64_t f0;
    uint64_t f1;
} Sh36;
typedef struct {
    int64_t f0;
    int64_t f1;
    Sh36 f2;
} Sh37;
typedef struct {
    void* f0;
    double f1;
    uint64_t f2;
} Sh38;
typedef struct {
    uint16_t f0[2];
    uint8_t f1;
    uint32_t f2;
    int8_t f3;
    int32_t f4;
} Sh39;
typedef struct {
    float f0;
} Sh40;
typedef struct {
    int64_t f0;
} Sh41;
typedef struct {
    double f0;
    double f1;
    Sh41 f2;
} Sh42;
typedef struct {
    double f0;
} Sh43;
typedef struct {
    float f0;
    float f1;
    float f2;
    float f3;
} Sh44;
typedef struct {
    float f0;
    float f1;
    float f2;
} Sh45;
typedef struct {
    void* f0;
    int64_t f1;
    uint64_t f2;
} Sh46;
typedef struct {
    _Bool f0[4];
} Sh47;
typedef struct {
    uint32_t f0[2];
    uint64_t f1;
    _Bool f2;
    Sh47 f3;
    double f4;
} Sh48;
typedef struct {
    int32_t f0;
} Sh49;
typedef struct {
    void* f0;
    _Bool f1;
    double f2;
} Sh50;
typedef struct {
    uint64_t f0;
} Sh51;
typedef struct {
    Sh51 f0;
} Sh52;
typedef struct {
    Sh52 f0;
    uint16_t f1;
} Sh53;
typedef struct {
    double f0;
    double f1[2];
    void* f2;
} Sh54;
typedef struct {
    int32_t f0;
} Sh55;
typedef struct {
    int64_t f0;
    uint32_t f1;
    int32_t f2;
} Sh56;
typedef struct {
    float f0;
} Sh57;
typedef struct {
    double f0;
} Sh58;
typedef struct {
    int64_t f0[2];
} Sh59;
typedef struct {
    float f0;
    float f1[3];
} Sh60;
typedef struct {
    uint16_t f0;
    int32_t f1;
} Sh61;
typedef struct {
    int8_t f0;
} Sh62;
typedef struct {
    int64_t f0;
} Sh63;
typedef struct {
    float f0;
    float f1;
    float f2;
    float f3;
    Sh63 f4;
} Sh64;
typedef struct {
    int16_t f0[3];
    int8_t f1;
    int16_t f2;
} Sh65;
typedef struct {
    Sh65 f0;
} Sh66;
typedef struct {
    int32_t f0;
    uint8_t f1[3];
    Sh66 f2;
} Sh67;
typedef struct {
    int32_t f0;
} Sh68;
typedef struct {
    uint8_t f0;
} Sh69;
typedef struct {
    float f0;
    float f1;
} Sh70;
typedef struct {
    _Bool f0;
    uint16_t f1[4];
    float f2;
    uint64_t f3;
} Sh71;
typedef struct {
    int32_t f0;
    int64_t f1[2];
    void* f2;
} Sh72;
typedef struct {
    uint16_t f0;
    int64_t f1;
} Sh73;
typedef struct {
    float f0;
    float f1;
    float f2[3];
    float f3;
} Sh74;
typedef struct {
    double f0;
} Sh75;
typedef struct {
    float f0[4];
    float f1;
    Sh75 f2;
} Sh76;
typedef struct {
    double f0;
    float f1;
    double f2;
} Sh77;
typedef struct {
    Sh77 f0;
} Sh78;
typedef struct {
    float f0;
    float f1[4];
    float f2;
} Sh79;
typedef struct {
    double f0[2];
    Sh79 f1;
} Sh80;
typedef struct {
    uint8_t f0;
    int8_t f1;
    int64_t f2;
    int8_t f3;
    uint64_t f4;
} Sh81;
typedef struct {
    int8_t f0;
    uint32_t f1;
} Sh82;
typedef struct {
    uint64_t f0;
    uint16_t f1;
} Sh83;
typedef struct {
    int32_t f0;
    uint8_t f1;
    Sh82 f2;
    int64_t f3;
    Sh83 f4;
} Sh84;

EXPORT int64_t f0(int16_t a0, double a1, float a2, float a3, double a4, float a5, Sh0 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f2 * 4.0));
    return acc;
}
EXPORT int64_t call_cb0(void *cbp) {
    typedef int64_t (*cbt)(int16_t, double, float, float, double, float, Sh0);
    cbt cb = (cbt)cbp;
    Sh0 s0 = {-671.5f, 754.0, 328.0};
    return cb((int16_t)2, 1.0, 2.0f, 1.0f, 1.0, 1.0f, s0);
}
EXPORT int64_t f1(Sh3 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)s0.f0.f0[0]);
    acc = FOLD(acc, (int64_t)s0.f0.f0[1]);
    acc = FOLD(acc, (int64_t)s0.f0.f0[2]);
    acc = FOLD(acc, (int64_t)s0.f0.f1);
    acc = FOLD(acc, (int64_t)s0.f1.f0);
    return acc;
}
EXPORT int64_t call_cb1(void *cbp) {
    typedef int64_t (*cbt)(Sh3);
    cbt cb = (cbt)cbp;
    Sh3 s0 = {{{(uint16_t)45204, (uint16_t)67, (uint16_t)35551}, (int64_t)1096775728686LL}, {1}};
    return cb(s0);
}
EXPORT int64_t f2(int64_t a0, int64_t a1, _Bool a2, void* a3, int8_t a4, uint32_t a5, int32_t a6, uint8_t a7, void* a8, Sh4 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)(uintptr_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)a5);
    acc = FOLD(acc, (int64_t)a6);
    acc = FOLD(acc, (int64_t)a7);
    acc = FOLD(acc, (int64_t)(uintptr_t)a8);
    acc = FOLD(acc, (int64_t)s0.f0);
    return acc;
}
EXPORT int64_t call_cb2(void *cbp) {
    typedef int64_t (*cbt)(int64_t, int64_t, _Bool, void*, int8_t, uint32_t, int32_t, uint8_t, void*, Sh4);
    cbt cb = (cbt)cbp;
    Sh4 s0 = {(int64_t)-74LL};
    return cb((int64_t)1LL, (int64_t)2LL, 0, (void*)(uintptr_t)16ULL, (int8_t)2, (uint32_t)3, (int32_t)0, (uint8_t)0, (void*)(uintptr_t)24ULL, s0);
}
EXPORT int64_t f3(int8_t a0, float a1, double a2, int8_t a3, uint16_t a4, float a5, float a6, float a7, Sh10 s0, Sh11 s1) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)(a6 * 4.0));
    acc = FOLD(acc, (int64_t)(a7 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)s1.f0);
    return acc;
}
EXPORT int64_t call_cb3(void *cbp) {
    typedef int64_t (*cbt)(int8_t, float, double, int8_t, uint16_t, float, float, float, Sh10, Sh11);
    cbt cb = (cbt)cbp;
    Sh10 s0 = {(uint32_t)56};
    Sh11 s1 = {(int64_t)-1099511627776LL};
    return cb((int8_t)3, 0.0f, 3.0, (int8_t)3, (uint16_t)3, 2.0f, 3.0f, 1.0f, s0, s1);
}
EXPORT Sh18 f4(float a0, float a1, double a2, double a3, float a4, float a5, double a6, double a7, float a8) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8) % 7);
    Sh18 r;
    r.f0 = (double)(915.0 + d);
    r.f1 = (double)(-607.0 + d);
    r.f2 = (double)(459.75 + d);
    return r;
}
EXPORT int64_t call_cb4(void *cbp) {
    typedef Sh18 (*cbt)(float, float, double, double, float, float, double, double, float);
    cbt cb = (cbt)cbp;
    Sh18 r = cb(3.0f, 0.0f, 2.0, 1.0, 0.0f, 1.0f, 0.0, 3.0, 3.0f);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f2 * 4.0));
    return acc;
}
EXPORT Sh20 f5(Sh20 s0) {
    int64_t d = 0;
    Sh20 r;
    r.f0 = (int32_t)(s0.f0 + d);
    r.f1.f0[0] = (float)(s0.f1.f0[0] + d);
    r.f1.f0[1] = (float)(s0.f1.f0[1] + d);
    r.f2 = s0.f2;
    return r;
}
EXPORT int64_t call_cb5(void *cbp) {
    typedef Sh20 (*cbt)(Sh20);
    cbt cb = (cbt)cbp;
    Sh20 s0 = {(int32_t)2147483640, {{520.75f, 227.75f}}, 0};
    Sh20 r = cb(s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)(r.f1.f0[0] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1.f0[1] * 4.0));
    acc = FOLD(acc, (int64_t)r.f2);
    return acc;
}
EXPORT Sh24 f6(int8_t a0, int64_t a1, int64_t a2, int32_t a3, Sh24 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3) % 7);
    Sh24 r;
    r.f0 = (double)(s0.f0 + d);
    r.f1 = (float)(s0.f1 + d);
    r.f2.f0 = (uint8_t)(s0.f2.f0 + d);
    r.f3 = (float)(s0.f3 + d);
    return r;
}
EXPORT int64_t call_cb6(void *cbp) {
    typedef Sh24 (*cbt)(int8_t, int64_t, int64_t, int32_t, Sh24);
    cbt cb = (cbt)cbp;
    Sh24 s0 = {260.5, 624.25f, {(uint8_t)213}, -12.0f};
    Sh24 r = cb((int8_t)2, (int64_t)1LL, (int64_t)2LL, (int32_t)3, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1 * 4.0));
    acc = FOLD(acc, (int64_t)r.f2.f0);
    acc = FOLD(acc, (int64_t)(r.f3 * 4.0));
    return acc;
}
EXPORT int64_t f7(double a0, double a1, uint8_t a2, float a3, Sh25 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f0[0]);
    acc = FOLD(acc, (int64_t)s0.f0[1]);
    acc = FOLD(acc, (int64_t)s0.f0[2]);
    acc = FOLD(acc, (int64_t)s0.f0[3]);
    return acc;
}
EXPORT int64_t call_cb7(void *cbp) {
    typedef int64_t (*cbt)(double, double, uint8_t, float, Sh25);
    cbt cb = (cbt)cbp;
    Sh25 s0 = {{(uint8_t)178, (uint8_t)210, (uint8_t)160, (uint8_t)61}};
    return cb(2.0, 2.0, (uint8_t)1, 3.0f, s0);
}
EXPORT int64_t f8(float a0, void* a1, uint16_t a2, uint32_t a3, int16_t a4, _Bool a5, Sh26 s0, int64_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(uintptr_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)a5);
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb8(void *cbp) {
    typedef int64_t (*cbt)(float, void*, uint16_t, uint32_t, int16_t, _Bool, Sh26, int64_t);
    cbt cb = (cbt)cbp;
    Sh26 s0 = {812.75f};
    return cb(0.0f, (void*)(uintptr_t)24ULL, (uint16_t)2, (uint32_t)3, (int16_t)1, 1, s0, (int64_t)-1099511627776LL);
}
EXPORT Sh29 f9(uint64_t a0, _Bool a1, int16_t a2, uint16_t a3, int32_t a4, int8_t a5, uint8_t a6, void* a7) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * ((int64_t)(uintptr_t)a7 / 8)) % 7);
    Sh29 r;
    r.f0 = (float)(-453.0f + d);
    r.f1 = (float)(-365.75f + d);
    r.f2 = (float)(63.0f + d);
    r.f3.f0 = (int8_t)((int8_t)101 + d);
    r.f3.f1.f0 = (float)(260.75f + d);
    r.f3.f1.f1 = (float)(-21.75f + d);
    r.f3.f1.f2 = (float)(914.75f + d);
    r.f3.f1.f3 = (float)(256.25f + d);
    return r;
}
EXPORT int64_t call_cb9(void *cbp) {
    typedef Sh29 (*cbt)(uint64_t, _Bool, int16_t, uint16_t, int32_t, int8_t, uint8_t, void*);
    cbt cb = (cbt)cbp;
    Sh29 r = cb((uint64_t)1ULL, 0, (int16_t)1, (uint16_t)3, (int32_t)1, (int8_t)3, (uint8_t)2, (void*)(uintptr_t)16ULL);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f2 * 4.0));
    acc = FOLD(acc, (int64_t)r.f3.f0);
    acc = FOLD(acc, (int64_t)(r.f3.f1.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f3.f1.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f3.f1.f2 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f3.f1.f3 * 4.0));
    return acc;
}
EXPORT Sh30 f10(double a0, float a1, int64_t a2, float a3, uint64_t a4, double a5, double a6, void* a7, float a8) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * ((int64_t)(uintptr_t)a7 / 8) + 9 * (int64_t)a8) % 7);
    Sh30 r;
    r.f0 = (uint64_t)((uint64_t)29647761564ULL + d);
    return r;
}
EXPORT int64_t call_cb10(void *cbp) {
    typedef Sh30 (*cbt)(double, float, int64_t, float, uint64_t, double, double, void*, float);
    cbt cb = (cbt)cbp;
    Sh30 r = cb(0.0, 3.0f, (int64_t)0LL, 3.0f, (uint64_t)1ULL, 1.0, 2.0, (void*)(uintptr_t)0ULL, 0.0f);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    return acc;
}
EXPORT Sh32 f11(uint32_t a0, void* a1, void* a2, int32_t a3, uint32_t a4, int32_t a5, double a6, _Bool a7) {
    int64_t d = ((1 * (int64_t)a0 + 2 * ((int64_t)(uintptr_t)a1 / 8) + 3 * ((int64_t)(uintptr_t)a2 / 8) + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7) % 7);
    Sh32 r;
    r.f0 = (float)(-386.25f + d);
    r.f1.f0[0] = (int32_t)((int32_t)582071138 + d);
    r.f1.f0[1] = (int32_t)((int32_t)48 + d);
    r.f1.f0[2] = (int32_t)((int32_t)-2015925501 + d);
    r.f1.f1 = (uint64_t)((uint64_t)423581718179ULL + d);
    return r;
}
EXPORT int64_t call_cb11(void *cbp) {
    typedef Sh32 (*cbt)(uint32_t, void*, void*, int32_t, uint32_t, int32_t, double, _Bool);
    cbt cb = (cbt)cbp;
    Sh32 r = cb((uint32_t)1, (void*)(uintptr_t)8ULL, (void*)(uintptr_t)8ULL, (int32_t)2, (uint32_t)1, (int32_t)3, 3.0, 1);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0 * 4.0));
    acc = FOLD(acc, (int64_t)r.f1.f0[0]);
    acc = FOLD(acc, (int64_t)r.f1.f0[1]);
    acc = FOLD(acc, (int64_t)r.f1.f0[2]);
    acc = FOLD(acc, (int64_t)r.f1.f1);
    return acc;
}
EXPORT Sh33 f12(int8_t a0, int64_t a1, uint32_t a2, uint32_t a3, int64_t a4, float a5, Sh33 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5) % 7);
    Sh33 r;
    r.f0 = (float)(s0.f0 + d);
    r.f1 = s0.f1;
    return r;
}
EXPORT int64_t call_cb12(void *cbp) {
    typedef Sh33 (*cbt)(int8_t, int64_t, uint32_t, uint32_t, int64_t, float, Sh33);
    cbt cb = (cbt)cbp;
    Sh33 s0 = {308.0f, (void*)(uintptr_t)5245722536ULL};
    Sh33 r = cb((int8_t)1, (int64_t)0LL, (uint32_t)0, (uint32_t)3, (int64_t)1LL, 1.0f, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(uintptr_t)r.f1);
    return acc;
}
EXPORT int64_t f13(uint64_t a0, void* a1, void* a2, void* a3, int16_t a4, _Bool t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)(uintptr_t)a1);
    acc = FOLD(acc, (int64_t)(uintptr_t)a2);
    acc = FOLD(acc, (int64_t)(uintptr_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb13(void *cbp) {
    typedef int64_t (*cbt)(uint64_t, void*, void*, void*, int16_t, _Bool);
    cbt cb = (cbt)cbp;
    return cb((uint64_t)0ULL, (void*)(uintptr_t)0ULL, (void*)(uintptr_t)24ULL, (void*)(uintptr_t)0ULL, (int16_t)2, 0);
}
EXPORT int64_t f14(Sh35 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)s0.f0.f0);
    acc = FOLD(acc, (int64_t)(uintptr_t)s0.f0.f1);
    acc = FOLD(acc, (int64_t)s0.f0.f2);
    return acc;
}
EXPORT int64_t call_cb14(void *cbp) {
    typedef int64_t (*cbt)(Sh35);
    cbt cb = (cbt)cbp;
    Sh35 s0 = {{(int16_t)9776, (void*)(uintptr_t)5808274256ULL, (int8_t)62}};
    return cb(s0);
}
EXPORT int64_t f15(Sh37 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)s0.f1);
    acc = FOLD(acc, (int64_t)s0.f2.f0);
    acc = FOLD(acc, (int64_t)s0.f2.f1);
    return acc;
}
EXPORT int64_t call_cb15(void *cbp) {
    typedef int64_t (*cbt)(Sh37);
    cbt cb = (cbt)cbp;
    Sh37 s0 = {(int64_t)1099511627769LL, (int64_t)-633206501827LL, {(int64_t)-82LL, (uint64_t)0ULL}};
    return cb(s0);
}
EXPORT Sh38 f16(void* a0, uint16_t a1, int64_t a2, uint32_t a3, uint32_t a4, _Bool a5, uint32_t a6, uint32_t a7) {
    int64_t d = ((1 * ((int64_t)(uintptr_t)a0 / 8) + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7) % 7);
    Sh38 r;
    r.f0 = (void*)(uintptr_t)818091840ULL;
    r.f1 = (double)(378.75 + d);
    r.f2 = (uint64_t)((uint64_t)1099511627769ULL + d);
    return r;
}
EXPORT int64_t call_cb16(void *cbp) {
    typedef Sh38 (*cbt)(void*, uint16_t, int64_t, uint32_t, uint32_t, _Bool, uint32_t, uint32_t);
    cbt cb = (cbt)cbp;
    Sh38 r = cb((void*)(uintptr_t)16ULL, (uint16_t)1, (int64_t)0LL, (uint32_t)3, (uint32_t)3, 0, (uint32_t)0, (uint32_t)0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(uintptr_t)r.f0);
    acc = FOLD(acc, (int64_t)(r.f1 * 4.0));
    acc = FOLD(acc, (int64_t)r.f2);
    return acc;
}
EXPORT int64_t f17(double a0, float a1, float a2, float a3, int16_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)(a2 * 4.0));
    acc = FOLD(acc, (int64_t)(a3 * 4.0));
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb17(void *cbp) {
    typedef int64_t (*cbt)(double, float, float, float, int16_t);
    cbt cb = (cbt)cbp;
    return cb(3.0, 0.0f, 0.0f, 3.0f, (int16_t)-2459);
}
EXPORT Sh48 f18(double a0, float a1, double a2, float a3, float a4, float a5, float a6, double a7, uint64_t a8, float a9, Sh48 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8 + 10 * (int64_t)a9) % 7);
    Sh48 r;
    r.f0[0] = (uint32_t)(s0.f0[0] + d);
    r.f0[1] = (uint32_t)(s0.f0[1] + d);
    r.f1 = (uint64_t)(s0.f1 + d);
    r.f2 = s0.f2;
    r.f3.f0[0] = s0.f3.f0[0];
    r.f3.f0[1] = s0.f3.f0[1];
    r.f3.f0[2] = s0.f3.f0[2];
    r.f3.f0[3] = s0.f3.f0[3];
    r.f4 = (double)(s0.f4 + d);
    return r;
}
EXPORT int64_t call_cb18(void *cbp) {
    typedef Sh48 (*cbt)(double, float, double, float, float, float, float, double, uint64_t, float, Sh48);
    cbt cb = (cbt)cbp;
    Sh48 s0 = {{(uint32_t)2847481887, (uint32_t)4294967288}, (uint64_t)77ULL, 0, {{0, 0, 1, 1}}, -91.25};
    Sh48 r = cb(2.0, 2.0f, 2.0, 0.0f, 0.0f, 0.0f, 2.0f, 1.0, (uint64_t)3ULL, 0.0f, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0[0]);
    acc = FOLD(acc, (int64_t)r.f0[1]);
    acc = FOLD(acc, (int64_t)r.f1);
    acc = FOLD(acc, (int64_t)r.f2);
    acc = FOLD(acc, (int64_t)r.f3.f0[0]);
    acc = FOLD(acc, (int64_t)r.f3.f0[1]);
    acc = FOLD(acc, (int64_t)r.f3.f0[2]);
    acc = FOLD(acc, (int64_t)r.f3.f0[3]);
    acc = FOLD(acc, (int64_t)(r.f4 * 4.0));
    return acc;
}
EXPORT Sh49 f19(double a0, int32_t a1, float a2, float a3, float a4, double a5, double a6, double a7, float a8, void* a9, Sh49 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8 + 10 * ((int64_t)(uintptr_t)a9 / 8)) % 7);
    Sh49 r;
    r.f0 = (int32_t)(s0.f0 + d);
    return r;
}
EXPORT int64_t call_cb19(void *cbp) {
    typedef Sh49 (*cbt)(double, int32_t, float, float, float, double, double, double, float, void*, Sh49);
    cbt cb = (cbt)cbp;
    Sh49 s0 = {(int32_t)608686524};
    Sh49 r = cb(1.0, (int32_t)3, 2.0f, 0.0f, 2.0f, 1.0, 3.0, 3.0, 3.0f, (void*)(uintptr_t)0ULL, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    return acc;
}
EXPORT int64_t f20(Sh50 s0, uint8_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(uintptr_t)s0.f0);
    acc = FOLD(acc, (int64_t)s0.f1);
    acc = FOLD(acc, (int64_t)(s0.f2 * 4.0));
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb20(void *cbp) {
    typedef int64_t (*cbt)(Sh50, uint8_t);
    cbt cb = (cbt)cbp;
    Sh50 s0 = {(void*)(uintptr_t)4153817200ULL, 1, -620.5};
    return cb(s0, (uint8_t)177);
}
EXPORT int64_t f21(uint64_t a0, float a1, uint16_t a2, Sh53 s0, int32_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)s0.f0.f0.f0);
    acc = FOLD(acc, (int64_t)s0.f1);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb21(void *cbp) {
    typedef int64_t (*cbt)(uint64_t, float, uint16_t, Sh53, int32_t);
    cbt cb = (cbt)cbp;
    Sh53 s0 = {{{(uint64_t)17ULL}}, (uint16_t)65528};
    return cb((uint64_t)3ULL, 3.0f, (uint16_t)0, s0, (int32_t)-2147483648);
}
EXPORT int64_t f22(int64_t a0, uint32_t a1, uint16_t a2, uint16_t a3, int64_t a4, double a5, float a6, Sh54 s0, _Bool t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)(a6 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f1[0] * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f1[1] * 4.0));
    acc = FOLD(acc, (int64_t)(uintptr_t)s0.f2);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb22(void *cbp) {
    typedef int64_t (*cbt)(int64_t, uint32_t, uint16_t, uint16_t, int64_t, double, float, Sh54, _Bool);
    cbt cb = (cbt)cbp;
    Sh54 s0 = {-437.0, {376.5, -591.75}, (void*)(uintptr_t)907195776ULL};
    return cb((int64_t)2LL, (uint32_t)1, (uint16_t)1, (uint16_t)1, (int64_t)0LL, 0.0, 0.0f, s0, 0);
}
EXPORT int64_t f23(double a0, double a1, uint32_t a2, int8_t a3, double a4, double a5, double a6, float a7, double a8, Sh55 s0, uint8_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)(a4 * 4.0));
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)(a6 * 4.0));
    acc = FOLD(acc, (int64_t)(a7 * 4.0));
    acc = FOLD(acc, (int64_t)(a8 * 4.0));
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb23(void *cbp) {
    typedef int64_t (*cbt)(double, double, uint32_t, int8_t, double, double, double, float, double, Sh55, uint8_t);
    cbt cb = (cbt)cbp;
    Sh55 s0 = {(int32_t)-2147483648};
    return cb(3.0, 3.0, (uint32_t)0, (int8_t)1, 3.0, 2.0, 3.0, 2.0f, 1.0, s0, (uint8_t)0);
}
EXPORT int64_t f24(int32_t a0, int64_t a1, int64_t a2, uint16_t a3, uint8_t a4, double a5, _Bool a6, uint8_t a7, int8_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)(a5 * 4.0));
    acc = FOLD(acc, (int64_t)a6);
    acc = FOLD(acc, (int64_t)a7);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb24(void *cbp) {
    typedef int64_t (*cbt)(int32_t, int64_t, int64_t, uint16_t, uint8_t, double, _Bool, uint8_t, int8_t);
    cbt cb = (cbt)cbp;
    return cb((int32_t)0, (int64_t)2LL, (int64_t)2LL, (uint16_t)2, (uint8_t)0, 2.0, 0, (uint8_t)1, (int8_t)-71);
}
EXPORT Sh56 f25(void* a0, int8_t a1, _Bool a2, Sh56 s0) {
    int64_t d = ((1 * ((int64_t)(uintptr_t)a0 / 8) + 2 * (int64_t)a1 + 3 * (int64_t)a2) % 7);
    Sh56 r;
    r.f0 = (int64_t)(s0.f0 + d);
    r.f1 = (uint32_t)(s0.f1 + d);
    r.f2 = (int32_t)(s0.f2 + d);
    return r;
}
EXPORT int64_t call_cb25(void *cbp) {
    typedef Sh56 (*cbt)(void*, int8_t, _Bool, Sh56);
    cbt cb = (cbt)cbp;
    Sh56 s0 = {(int64_t)-1099511627776LL, (uint32_t)2759042540, (int32_t)-1090363860};
    Sh56 r = cb((void*)(uintptr_t)8ULL, (int8_t)2, 1, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1);
    acc = FOLD(acc, (int64_t)r.f2);
    return acc;
}
EXPORT int64_t f26(int32_t a0, int8_t a1, uint16_t a2, int16_t a3, int64_t a4, int64_t a5, Sh57 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)a5);
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    return acc;
}
EXPORT int64_t call_cb26(void *cbp) {
    typedef int64_t (*cbt)(int32_t, int8_t, uint16_t, int16_t, int64_t, int64_t, Sh57);
    cbt cb = (cbt)cbp;
    Sh57 s0 = {-648.75f};
    return cb((int32_t)0, (int8_t)0, (uint16_t)0, (int16_t)2, (int64_t)3LL, (int64_t)0LL, s0);
}
EXPORT int64_t f27(Sh58 s0, uint64_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(s0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb27(void *cbp) {
    typedef int64_t (*cbt)(Sh58, uint64_t);
    cbt cb = (cbt)cbp;
    Sh58 s0 = {-17.5};
    return cb(s0, (uint64_t)804125581257ULL);
}
EXPORT Sh64 f28(uint16_t a0, uint32_t a1) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1) % 7);
    Sh64 r;
    r.f0 = (float)(-355.75f + d);
    r.f1 = (float)(-108.5f + d);
    r.f2 = (float)(-786.75f + d);
    r.f3 = (float)(-663.75f + d);
    r.f4.f0 = (int64_t)((int64_t)275676724947LL + d);
    return r;
}
EXPORT int64_t call_cb28(void *cbp) {
    typedef Sh64 (*cbt)(uint16_t, uint32_t);
    cbt cb = (cbt)cbp;
    Sh64 r = cb((uint16_t)3, (uint32_t)0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f2 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f3 * 4.0));
    acc = FOLD(acc, (int64_t)r.f4.f0);
    return acc;
}
EXPORT int64_t f29(int8_t a0, uint64_t a1, uint32_t a2, Sh67 s0, Sh68 s1, int16_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)a1);
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)s0.f1[0]);
    acc = FOLD(acc, (int64_t)s0.f1[1]);
    acc = FOLD(acc, (int64_t)s0.f1[2]);
    acc = FOLD(acc, (int64_t)s0.f2.f0.f0[0]);
    acc = FOLD(acc, (int64_t)s0.f2.f0.f0[1]);
    acc = FOLD(acc, (int64_t)s0.f2.f0.f0[2]);
    acc = FOLD(acc, (int64_t)s0.f2.f0.f1);
    acc = FOLD(acc, (int64_t)s0.f2.f0.f2);
    acc = FOLD(acc, (int64_t)s1.f0);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb29(void *cbp) {
    typedef int64_t (*cbt)(int8_t, uint64_t, uint32_t, Sh67, Sh68, int16_t);
    cbt cb = (cbt)cbp;
    Sh67 s0 = {(int32_t)63, {(uint8_t)59, (uint8_t)17, (uint8_t)248}, {{{(int16_t)10, (int16_t)20143, (int16_t)8935}, (int8_t)25, (int16_t)52}}};
    Sh68 s1 = {(int32_t)80};
    return cb((int8_t)2, (uint64_t)2ULL, (uint32_t)3, s0, s1, (int16_t)-92);
}
EXPORT Sh69 f30(float a0, float a1, float a2, float a3, double a4, double a5, double a6, float a7, float a8, double a9, Sh69 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8 + 10 * (int64_t)a9) % 7);
    Sh69 r;
    r.f0 = (uint8_t)(s0.f0 + d);
    return r;
}
EXPORT int64_t call_cb30(void *cbp) {
    typedef Sh69 (*cbt)(float, float, float, float, double, double, double, float, float, double, Sh69);
    cbt cb = (cbt)cbp;
    Sh69 s0 = {(uint8_t)200};
    Sh69 r = cb(0.0f, 0.0f, 2.0f, 1.0f, 0.0, 1.0, 1.0, 3.0f, 2.0f, 3.0, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    return acc;
}
EXPORT Sh70 f31(double a0, double a1, Sh70 s0) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1) % 7);
    Sh70 r;
    r.f0 = (float)(s0.f0 + d);
    r.f1 = (float)(s0.f1 + d);
    return r;
}
EXPORT int64_t call_cb31(void *cbp) {
    typedef Sh70 (*cbt)(double, double, Sh70);
    cbt cb = (cbt)cbp;
    Sh70 s0 = {534.0f, 757.0f};
    Sh70 r = cb(0.0, 1.0, s0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1 * 4.0));
    return acc;
}
EXPORT Sh71 f32(float a0, double a1, double a2, float a3, float a4, double a5, double a6) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6) % 7);
    Sh71 r;
    r.f0 = 0;
    r.f1[0] = (uint16_t)((uint16_t)21988 + d);
    r.f1[1] = (uint16_t)((uint16_t)65528 + d);
    r.f1[2] = (uint16_t)((uint16_t)22092 + d);
    r.f1[3] = (uint16_t)((uint16_t)0 + d);
    r.f2 = (float)(-872.0f + d);
    r.f3 = (uint64_t)((uint64_t)267799521970ULL + d);
    return r;
}
EXPORT int64_t call_cb32(void *cbp) {
    typedef Sh71 (*cbt)(float, double, double, float, float, double, double);
    cbt cb = (cbt)cbp;
    Sh71 r = cb(0.0f, 3.0, 2.0, 0.0f, 1.0f, 1.0, 3.0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1[0]);
    acc = FOLD(acc, (int64_t)r.f1[1]);
    acc = FOLD(acc, (int64_t)r.f1[2]);
    acc = FOLD(acc, (int64_t)r.f1[3]);
    acc = FOLD(acc, (int64_t)(r.f2 * 4.0));
    acc = FOLD(acc, (int64_t)r.f3);
    return acc;
}
EXPORT int64_t f33(Sh72 s0) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)s0.f0);
    acc = FOLD(acc, (int64_t)s0.f1[0]);
    acc = FOLD(acc, (int64_t)s0.f1[1]);
    acc = FOLD(acc, (int64_t)(uintptr_t)s0.f2);
    return acc;
}
EXPORT int64_t call_cb33(void *cbp) {
    typedef int64_t (*cbt)(Sh72);
    cbt cb = (cbt)cbp;
    Sh72 s0 = {(int32_t)-1705101173, {(int64_t)1099511627769LL, (int64_t)408201407721LL}, (void*)(uintptr_t)570605544ULL};
    return cb(s0);
}
EXPORT Sh73 f34(uint64_t a0, int8_t a1, double a2, int64_t a3, int8_t a4, double a5, _Bool a6) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6) % 7);
    Sh73 r;
    r.f0 = (uint16_t)((uint16_t)65528 + d);
    r.f1 = (int64_t)((int64_t)1099511627769LL + d);
    return r;
}
EXPORT int64_t call_cb34(void *cbp) {
    typedef Sh73 (*cbt)(uint64_t, int8_t, double, int64_t, int8_t, double, _Bool);
    cbt cb = (cbt)cbp;
    Sh73 r = cb((uint64_t)2ULL, (int8_t)3, 1.0, (int64_t)0LL, (int8_t)0, 0.0, 0);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1);
    return acc;
}
EXPORT Sh76 f35(uint32_t a0, uint32_t a1, uint32_t a2, int64_t a3, uint32_t a4) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4) % 7);
    Sh76 r;
    r.f0[0] = (float)(-886.25f + d);
    r.f0[1] = (float)(561.25f + d);
    r.f0[2] = (float)(576.0f + d);
    r.f0[3] = (float)(315.5f + d);
    r.f1 = (float)(405.25f + d);
    r.f2.f0 = (double)(-862.5 + d);
    return r;
}
EXPORT int64_t call_cb35(void *cbp) {
    typedef Sh76 (*cbt)(uint32_t, uint32_t, uint32_t, int64_t, uint32_t);
    cbt cb = (cbt)cbp;
    Sh76 r = cb((uint32_t)1, (uint32_t)2, (uint32_t)0, (int64_t)2LL, (uint32_t)2);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(r.f0[0] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[1] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[2] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f0[3] * 4.0));
    acc = FOLD(acc, (int64_t)(r.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(r.f2.f0 * 4.0));
    return acc;
}
EXPORT int64_t f36(double a0, double a1, uint8_t a2, int16_t a3, uint8_t a4, void* a5, float a6, float a7, int32_t a8, int32_t t) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)(a0 * 4.0));
    acc = FOLD(acc, (int64_t)(a1 * 4.0));
    acc = FOLD(acc, (int64_t)a2);
    acc = FOLD(acc, (int64_t)a3);
    acc = FOLD(acc, (int64_t)a4);
    acc = FOLD(acc, (int64_t)(uintptr_t)a5);
    acc = FOLD(acc, (int64_t)(a6 * 4.0));
    acc = FOLD(acc, (int64_t)(a7 * 4.0));
    acc = FOLD(acc, (int64_t)a8);
    acc = FOLD(acc, (int64_t)t);
    return acc;
}
EXPORT int64_t call_cb36(void *cbp) {
    typedef int64_t (*cbt)(double, double, uint8_t, int16_t, uint8_t, void*, float, float, int32_t, int32_t);
    cbt cb = (cbt)cbp;
    return cb(3.0, 0.0, (uint8_t)3, (int16_t)1, (uint8_t)0, (void*)(uintptr_t)8ULL, 3.0f, 0.0f, (int32_t)0, (int32_t)17);
}
EXPORT int64_t f37(_Bool a0, Sh78 s0, Sh80 s1) {
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)a0);
    acc = FOLD(acc, (int64_t)(s0.f0.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f0.f1 * 4.0));
    acc = FOLD(acc, (int64_t)(s0.f0.f2 * 4.0));
    acc = FOLD(acc, (int64_t)(s1.f0[0] * 4.0));
    acc = FOLD(acc, (int64_t)(s1.f0[1] * 4.0));
    acc = FOLD(acc, (int64_t)(s1.f1.f0 * 4.0));
    acc = FOLD(acc, (int64_t)(s1.f1.f1[0] * 4.0));
    acc = FOLD(acc, (int64_t)(s1.f1.f1[1] * 4.0));
    acc = FOLD(acc, (int64_t)(s1.f1.f1[2] * 4.0));
    acc = FOLD(acc, (int64_t)(s1.f1.f1[3] * 4.0));
    acc = FOLD(acc, (int64_t)(s1.f1.f2 * 4.0));
    return acc;
}
EXPORT int64_t call_cb37(void *cbp) {
    typedef int64_t (*cbt)(_Bool, Sh78, Sh80);
    cbt cb = (cbt)cbp;
    Sh78 s0 = {{99.25, 815.0f, -200.0}};
    Sh80 s1 = {{812.5, 777.0}, {362.25f, {-827.25f, -544.25f, 881.25f, -817.0f}, -723.0f}};
    return cb(0, s0, s1);
}
EXPORT Sh81 f38(float a0, float a1, float a2, float a3, double a4, float a5, double a6, float a7, float a8) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * (int64_t)a2 + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8) % 7);
    Sh81 r;
    r.f0 = (uint8_t)((uint8_t)248 + d);
    r.f1 = (int8_t)((int8_t)60 + d);
    r.f2 = (int64_t)((int64_t)606001182078LL + d);
    r.f3 = (int8_t)((int8_t)-128 + d);
    r.f4 = (uint64_t)((uint64_t)897778667751ULL + d);
    return r;
}
EXPORT int64_t call_cb38(void *cbp) {
    typedef Sh81 (*cbt)(float, float, float, float, double, float, double, float, float);
    cbt cb = (cbt)cbp;
    Sh81 r = cb(1.0f, 1.0f, 2.0f, 0.0f, 2.0, 3.0f, 2.0, 2.0f, 1.0f);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1);
    acc = FOLD(acc, (int64_t)r.f2);
    acc = FOLD(acc, (int64_t)r.f3);
    acc = FOLD(acc, (int64_t)r.f4);
    return acc;
}
EXPORT Sh84 f39(uint64_t a0, _Bool a1, void* a2, _Bool a3, int64_t a4, int8_t a5, uint32_t a6, int8_t a7, int16_t a8) {
    int64_t d = ((1 * (int64_t)a0 + 2 * (int64_t)a1 + 3 * ((int64_t)(uintptr_t)a2 / 8) + 4 * (int64_t)a3 + 5 * (int64_t)a4 + 6 * (int64_t)a5 + 7 * (int64_t)a6 + 8 * (int64_t)a7 + 9 * (int64_t)a8) % 7);
    Sh84 r;
    r.f0 = (int32_t)((int32_t)-1831492232 + d);
    r.f1 = (uint8_t)((uint8_t)139 + d);
    r.f2.f0 = (int8_t)((int8_t)-39 + d);
    r.f2.f1 = (uint32_t)((uint32_t)27 + d);
    r.f3 = (int64_t)((int64_t)262067272900LL + d);
    r.f4.f0 = (uint64_t)((uint64_t)983304507063ULL + d);
    r.f4.f1 = (uint16_t)((uint16_t)15858 + d);
    return r;
}
EXPORT int64_t call_cb39(void *cbp) {
    typedef Sh84 (*cbt)(uint64_t, _Bool, void*, _Bool, int64_t, int8_t, uint32_t, int8_t, int16_t);
    cbt cb = (cbt)cbp;
    Sh84 r = cb((uint64_t)0ULL, 1, (void*)(uintptr_t)0ULL, 1, (int64_t)2LL, (int8_t)0, (uint32_t)3, (int8_t)0, (int16_t)3);
    int64_t acc = 0;
    acc = FOLD(acc, (int64_t)r.f0);
    acc = FOLD(acc, (int64_t)r.f1);
    acc = FOLD(acc, (int64_t)r.f2.f0);
    acc = FOLD(acc, (int64_t)r.f2.f1);
    acc = FOLD(acc, (int64_t)r.f3);
    acc = FOLD(acc, (int64_t)r.f4.f0);
    acc = FOLD(acc, (int64_t)r.f4.f1);
    return acc;
}
