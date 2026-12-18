/* The register probe of the C calls on AArch64 (9.714). Two functions written in assembly, so that the registers are known to the instruction:
   probe_cb(cb, arg, out) loads a magic value into x19-x29 and the low halves of d8-d15, calls cb(arg) (a Siqod `@export(c)` function) and
   writes into out[0] one bit for each register that does not hold its value after the call (bit 0 is x19, bit 10 is x29, bits 12 to 19 are
   d8 to d15, bit 31 is the stack pointer), and returns what cb returned. It keeps its own registers for the caller, as AAPCS64 asks.
   probe_clobber() uses and trashes every register a C function may (x0-x17, v0-v7, v16-v31, and x19-x28 and d8-d15 after saving them), so
   that a Siqod caller that keeps a value in one of them across the call finds it changed when the translation had not saved it.
   AAPCS64: x19-x28 and x29 are callee-saved, so are the low 64 bits of v8-v15 and nothing else of the vector registers; x18 is not touched
   (the platform register of Apple). Built with the C compiler for the target (`cc -shared -fPIC`, `-dynamiclib` on macOS). */
#if defined(__APPLE__)
#define SYM(n) "_" #n
#define FUNC(n) ""
#else
#define SYM(n) #n
#define FUNC(n) ".type " #n ", %function\n"
#endif

/* x(N) must hold 0x5A5A00000000004N-ish: the magic of x19..x29 is 0x5A5A000000000040 + N, of d8..d15 0x4000000000000000 + K. */
#define CHECK_X(N, BIT) \
  "movz x9, #0x5A5A, lsl #48\n" \
  "movk x9, #(0x40 + " #N ")\n" \
  "cmp x" #N ", x9\n" \
  "b.eq 1f\n" \
  "orr x4, x4, #(1 << " #BIT ")\n" \
  "1:\n"
#define CHECK_D(K, BIT) \
  "fmov x9, d" #K "\n" \
  "movz x10, #(0x4000 + " #K "), lsl #48\n" \
  "cmp x9, x10\n" \
  "b.eq 1f\n" \
  "orr x4, x4, #(1 << " #BIT ")\n" \
  "1:\n"
#define SET_X(N) "movz x" #N ", #0x5A5A, lsl #48\n" "movk x" #N ", #(0x40 + " #N ")\n"
#define SET_D(K) "movz x9, #(0x4000 + " #K "), lsl #48\n" "fmov d" #K ", x9\n"

#define SAVE_CALLEE \
  "stp x29, x30, [sp, #-192]!\n" \
  "mov x29, sp\n" \
  "stp x19, x20, [sp, #16]\n" "stp x21, x22, [sp, #32]\n" "stp x23, x24, [sp, #48]\n" "stp x25, x26, [sp, #64]\n" "stp x27, x28, [sp, #80]\n" \
  "stp d8, d9, [sp, #96]\n" "stp d10, d11, [sp, #112]\n" "stp d12, d13, [sp, #128]\n" "stp d14, d15, [sp, #144]\n"
#define RESTORE_CALLEE \
  "ldp x19, x20, [sp, #16]\n" "ldp x21, x22, [sp, #32]\n" "ldp x23, x24, [sp, #48]\n" "ldp x25, x26, [sp, #64]\n" "ldp x27, x28, [sp, #80]\n" \
  "ldp d8, d9, [sp, #96]\n" "ldp d10, d11, [sp, #112]\n" "ldp d12, d13, [sp, #128]\n" "ldp d14, d15, [sp, #144]\n" \
  "ldp x29, x30, [sp], #192\n"

__asm__(
  ".text\n.globl " SYM(probe_cb) "\n" FUNC(probe_cb) ".p2align 2\n" SYM(probe_cb) ":\n"
  SAVE_CALLEE
  "str x2, [sp, #160]\n"
  "mov x9, sp\n" "str x9, [sp, #168]\n"
  "mov x16, x0\n" "mov x0, x1\n"
  SET_X(19) SET_X(20) SET_X(21) SET_X(22) SET_X(23) SET_X(24) SET_X(25) SET_X(26) SET_X(27) SET_X(28) SET_X(29)
  SET_D(8) SET_D(9) SET_D(10) SET_D(11) SET_D(12) SET_D(13) SET_D(14) SET_D(15)
  "blr x16\n"
  "mov x4, #0\n"
  "mov x5, sp\n" "ldr x9, [sp, #168]\n" "cmp x5, x9\n" "b.eq 1f\n" "orr x4, x4, #(1 << 31)\n" "1:\n"
  CHECK_X(19, 0) CHECK_X(20, 1) CHECK_X(21, 2) CHECK_X(22, 3) CHECK_X(23, 4) CHECK_X(24, 5) CHECK_X(25, 6) CHECK_X(26, 7) CHECK_X(27, 8) CHECK_X(28, 9) CHECK_X(29, 10)
  CHECK_D(8, 12) CHECK_D(9, 13) CHECK_D(10, 14) CHECK_D(11, 15) CHECK_D(12, 16) CHECK_D(13, 17) CHECK_D(14, 18) CHECK_D(15, 19)
  "ldr x2, [sp, #160]\n" "str x4, [x2]\n"
  RESTORE_CALLEE
  "ret\n"
);

__asm__(
  ".text\n.globl " SYM(probe_clobber) "\n" FUNC(probe_clobber) ".p2align 2\n" SYM(probe_clobber) ":\n"
  SAVE_CALLEE
  /* a C function may use the callee-saved registers once it has saved them */
  "movz x19, #0xDEAD\n" "movz x20, #0xDEAD\n" "movz x21, #0xDEAD\n" "movz x22, #0xDEAD\n" "movz x23, #0xDEAD\n"
  "movz x24, #0xDEAD\n" "movz x25, #0xDEAD\n" "movz x26, #0xDEAD\n" "movz x27, #0xDEAD\n" "movz x28, #0xDEAD\n"
  "fmov d8, #2.0\n" "fmov d9, #2.0\n" "fmov d10, #2.0\n" "fmov d11, #2.0\n" "fmov d12, #2.0\n" "fmov d13, #2.0\n" "fmov d14, #2.0\n" "fmov d15, #2.0\n"
  /* and every caller-saved one (not x18) */
  "movz x0, #0xBAD\n" "movz x1, #0xBAD\n" "movz x2, #0xBAD\n" "movz x3, #0xBAD\n" "movz x4, #0xBAD\n" "movz x5, #0xBAD\n" "movz x6, #0xBAD\n" "movz x7, #0xBAD\n"
  "movz x8, #0xBAD\n" "movz x9, #0xBAD\n" "movz x10, #0xBAD\n" "movz x11, #0xBAD\n" "movz x12, #0xBAD\n" "movz x13, #0xBAD\n" "movz x14, #0xBAD\n" "movz x15, #0xBAD\n"
  "movz x16, #0xBAD\n" "movz x17, #0xBAD\n"
  "fmov d0, #3.0\n" "fmov d1, #3.0\n" "fmov d2, #3.0\n" "fmov d3, #3.0\n" "fmov d4, #3.0\n" "fmov d5, #3.0\n" "fmov d6, #3.0\n" "fmov d7, #3.0\n"
  "fmov d16, #3.0\n" "fmov d17, #3.0\n" "fmov d18, #3.0\n" "fmov d19, #3.0\n" "fmov d20, #3.0\n" "fmov d21, #3.0\n" "fmov d22, #3.0\n" "fmov d23, #3.0\n"
  "fmov d24, #3.0\n" "fmov d25, #3.0\n" "fmov d26, #3.0\n" "fmov d27, #3.0\n" "fmov d28, #3.0\n" "fmov d29, #3.0\n" "fmov d30, #3.0\n" "fmov d31, #3.0\n"
  "mov x0, #0\n"
  RESTORE_CALLEE
  "ret\n"
);
