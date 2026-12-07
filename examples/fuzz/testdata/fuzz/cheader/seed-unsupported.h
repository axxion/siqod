/* unsupported.h: what the reader cannot declare. Each of these is skipped and reported with its line; nothing else is lost. */
#include <stdio.h>
#include "not_here.h"
#define ONE 1
#define STRINGIFY(x) #x
#define PASTE(a, b) a##b
#define LOOP_A LOOP_B
#define LOOP_B LOOP_A
#define SHIFT_TOO_FAR (1 << 40)
#define DIVIDES_BY_ZERO (1 / 0)
#define A_NULL ((void *)0)
#define FROM_FLOAT (1.5 + 1)
#define OVERFLOWS (0x7fffffff + 1)
#define NO_BODY
#define ALIAS_OF_ONE ONE
#define ALIAS_OF_LOOP LOOP_A
#if UNKNOWN_FUNCTION(2) > 1
int branch_kept_with_a_note(void);
#else
int branch_dropped(void);
#endif
#if defined(__linux__) && 0
int never(void);
#elif 1
int elif_taken(void);
#endif
#error this is read, so it is reported
#bogus directive
#else
#endif
#pragma pack(push, 1)
struct packed_in_a_pragma { char c; int i; };
#pragma pack(pop)
#pragma pack(2)
struct packed_two { char c; int i; };
#pragma pack()
struct bit_fields { int a : 3; unsigned b : 5; };
struct flexible { int n; char tail[]; };
struct with_anonymous_member { int tag; union { int i; float f; }; };
struct __attribute__((packed)) packed_attr { char c; int i; };
struct __attribute__((aligned(16))) aligned_attr { char c; };
struct member_attr { char c; int i __attribute__((aligned(8))); };
struct has_long_double { long double ld; };
struct empty_struct { };
union two_ways { int i; float f; };
struct in_a_union_by_value { int tag; union two_ways u; };
struct outer_of_bad { struct bit_fields inside; };
typedef struct bit_fields bit_alias;
typedef long double ld_alias;
typedef int fixed_array[4];
long double returns_long_double(void);
float _Complex returns_complex(void);
__int128 returns_int128(void);
int takes_typeof(typeof(1) x);
int takes_va_list(const char *fmt, va_list args);
int takes_union(union two_ways u);
union two_ways returns_union(void);
int takes_packed(struct packed_attr p);
int takes_bits(struct bit_fields b);
int takes_outer_of_bad(struct outer_of_bad o);
int takes_bad_pointer(struct bit_fields *b, struct packed_two *p);
int takes_unknown(unknown_type u);
int takes_atomic(_Atomic(int) x);
int __vectorcall vector_call(int x);
int renamed_in_asm(int x) __asm__("other_name");
int attribute_vector(int x) __attribute__((vector_size(16)));
int old_style();
int variable_below;
extern int declared_variable;
int array_size_unknown(int n, int a[n]);
static int internal_function(int x);
static inline int inline_with_body(int x) { return x + 1; }
int kept(int x);
int kept(long x);
int (*function_returning_pointer(int))(double);
void *memory(size_t n);
int missing_semicolon(int x)
int next_after_missing(int y);
struct broken { int a; ??? };
int last_one(int z);
