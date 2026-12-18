__rcc_import "wchar";
#ifndef __RCC_WCHAR
#define __RCC_WCHAR
#define __STDC_VERSION_WCHAR_H__ __STDC_VERSION__
#include <stddef.h>
#define WCHAR_MIN (-2147483647-1)
#define WCHAR_MAX 2147483647
#define WEOF 4294967295U
#define WCHAR_WIDTH 32
#define WCHAR_UTF32 1
#endif
#define wmemchr(s,c,n) __rcc_search(0,wmemchr,(s),(c),(n))
#define wcschr(s,c) __rcc_search(0,wcschr,(s),(c))
#define wcsrchr(s,c) __rcc_search(0,wcsrchr,(s),(c))
#define wcspbrk(s,c) __rcc_search(0,wcspbrk,(s),(c))
#define wcsstr(s,c) __rcc_search(0,wcsstr,(s),(c))
