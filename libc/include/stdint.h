#ifndef __RCC_STDINT
#define __RCC_STDINT
#include <limits.h>
typedef signed char int8_t,int_least8_t,int_fast8_t;
typedef unsigned char uint8_t,uint_least8_t,uint_fast8_t;
typedef short int16_t,int_least16_t;
typedef unsigned short uint16_t,uint_least16_t;
typedef int int32_t,int_least32_t,int_fast16_t,int_fast32_t;
typedef unsigned int uint32_t,uint_least32_t,uint_fast16_t,uint_fast32_t;
typedef long int64_t,int_least64_t,int_fast64_t,intmax_t,intptr_t;
typedef unsigned long uint64_t,uint_least64_t,uint_fast64_t,uintmax_t,uintptr_t;
#define INT8_MIN SCHAR_MIN
#define INT8_MAX SCHAR_MAX
#define UINT8_MAX UCHAR_MAX
#define INT16_MIN SHRT_MIN
#define INT16_MAX SHRT_MAX
#define UINT16_MAX USHRT_MAX
#define INT32_MIN INT_MIN
#define INT32_MAX INT_MAX
#define UINT32_MAX UINT_MAX
#define INT64_MIN LONG_MIN
#define INT64_MAX LONG_MAX
#define UINT64_MAX ULONG_MAX
#define INTMAX_MIN LONG_MIN
#define INTMAX_MAX LONG_MAX
#define UINTMAX_MAX ULONG_MAX
#define INTPTR_MIN LONG_MIN
#define INTPTR_MAX LONG_MAX
#define UINTPTR_MAX ULONG_MAX
#define PTRDIFF_MIN LONG_MIN
#define PTRDIFF_MAX LONG_MAX
#define SIZE_MAX ULONG_MAX
#define INT8_C(x) x
#define INT16_C(x) x
#define INT32_C(x) x
#define INT64_C(x) x##L
#define UINT8_C(x) x
#define UINT16_C(x) x
#define UINT32_C(x) x##U
#define UINT64_C(x) x##UL
#define INTMAX_C(x) x##L
#define UINTMAX_C(x) x##UL
#endif
