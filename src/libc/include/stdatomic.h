#ifndef __RCC_STDATOMIC
#define __RCC_STDATOMIC
__rcc_import "stdatomic";
#define __STDC_VERSION_STDATOMIC_H__ __STDC_VERSION__

#define ATOMIC_BOOL_LOCK_FREE 2
#define ATOMIC_CHAR_LOCK_FREE 2
#define ATOMIC_CHAR8_T_LOCK_FREE 2
#define ATOMIC_CHAR16_T_LOCK_FREE 2
#define ATOMIC_CHAR32_T_LOCK_FREE 2
#define ATOMIC_WCHAR_T_LOCK_FREE 2
#define ATOMIC_SHORT_LOCK_FREE 2
#define ATOMIC_INT_LOCK_FREE 2
#define ATOMIC_LONG_LOCK_FREE 2
#define ATOMIC_LLONG_LOCK_FREE 2
#define ATOMIC_POINTER_LOCK_FREE 2
#define ATOMIC_FLAG_INIT { false }

typedef _Atomic(bool) atomic_bool;
typedef _Atomic(char) atomic_char;
typedef _Atomic(signed char) atomic_schar;
typedef _Atomic(unsigned char) atomic_uchar;
typedef _Atomic(short) atomic_short;
typedef _Atomic(unsigned short) atomic_ushort;
typedef _Atomic(int) atomic_int;
typedef _Atomic(unsigned int) atomic_uint;
typedef _Atomic(long) atomic_long;
typedef _Atomic(unsigned long) atomic_ulong;
typedef _Atomic(long long) atomic_llong;
typedef _Atomic(unsigned long long) atomic_ullong;
typedef _Atomic(unsigned char) atomic_char8_t;
typedef _Atomic(unsigned short) atomic_char16_t;
typedef _Atomic(unsigned int) atomic_char32_t;
typedef _Atomic(int) atomic_wchar_t;
typedef _Atomic(signed char) atomic_int_least8_t;
typedef _Atomic(unsigned char) atomic_uint_least8_t;
typedef _Atomic(short) atomic_int_least16_t;
typedef _Atomic(unsigned short) atomic_uint_least16_t;
typedef _Atomic(int) atomic_int_least32_t;
typedef _Atomic(unsigned int) atomic_uint_least32_t;
typedef _Atomic(long) atomic_int_least64_t;
typedef _Atomic(unsigned long) atomic_uint_least64_t;
typedef _Atomic(signed char) atomic_int_fast8_t;
typedef _Atomic(unsigned char) atomic_uint_fast8_t;
typedef _Atomic(int) atomic_int_fast16_t;
typedef _Atomic(unsigned int) atomic_uint_fast16_t;
typedef _Atomic(int) atomic_int_fast32_t;
typedef _Atomic(unsigned int) atomic_uint_fast32_t;
typedef _Atomic(long) atomic_int_fast64_t;
typedef _Atomic(unsigned long) atomic_uint_fast64_t;
typedef _Atomic(long) atomic_intptr_t;
typedef _Atomic(unsigned long) atomic_uintptr_t;
typedef _Atomic(unsigned long) atomic_size_t;
typedef _Atomic(long) atomic_ptrdiff_t;
typedef _Atomic(long) atomic_intmax_t;
typedef _Atomic(unsigned long) atomic_uintmax_t;

#define kill_dependency(x) ((void)0,(x))
#define atomic_init(p,v) __rcc_atomic_store((p),(v))
#define atomic_is_lock_free(p) __rcc_atomic_lock_free((p))
#define atomic_load(p) __rcc_atomic_load((p))
#define atomic_load_explicit(p,o) ((void)(o),__rcc_atomic_load((p)))
#define atomic_store(p,v) __rcc_atomic_store((p),(v))
#define atomic_store_explicit(p,v,o) ((void)(o),__rcc_atomic_store((p),(v)))
#define atomic_exchange(p,v) __rcc_atomic_exchange((p),(v))
#define atomic_exchange_explicit(p,v,o) ((void)(o),__rcc_atomic_exchange((p),(v)))
#define atomic_fetch_add(p,v) __rcc_atomic_add((p),(v))
#define atomic_fetch_add_explicit(p,v,o) ((void)(o),__rcc_atomic_add((p),(v)))
#define atomic_fetch_sub(p,v) __rcc_atomic_sub((p),(v))
#define atomic_fetch_sub_explicit(p,v,o) ((void)(o),__rcc_atomic_sub((p),(v)))
#define atomic_fetch_and(p,v) __rcc_atomic_and((p),(v))
#define atomic_fetch_and_explicit(p,v,o) ((void)(o),__rcc_atomic_and((p),(v)))
#define atomic_fetch_or(p,v) __rcc_atomic_or((p),(v))
#define atomic_fetch_or_explicit(p,v,o) ((void)(o),__rcc_atomic_or((p),(v)))
#define atomic_fetch_xor(p,v) __rcc_atomic_xor((p),(v))
#define atomic_fetch_xor_explicit(p,v,o) ((void)(o),__rcc_atomic_xor((p),(v)))
#define atomic_compare_exchange_weak(p,e,v) __rcc_atomic_compare((p),(e),(v))
#define atomic_compare_exchange_weak_explicit(p,e,v,s,f) ((void)(s),(void)(f),__rcc_atomic_compare((p),(e),(v)))
#define atomic_compare_exchange_strong(p,e,v) __rcc_atomic_compare((p),(e),(v))
#define atomic_compare_exchange_strong_explicit(p,e,v,s,f) ((void)(s),(void)(f),__rcc_atomic_compare((p),(e),(v)))
#endif
