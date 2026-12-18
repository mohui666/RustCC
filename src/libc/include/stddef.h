__rcc_import "stddef";
#define NULL ((void*)0)
#define offsetof(t,n) __rcc_offset(t,n)
#ifndef __RCC_NULLPTR_T
#define __RCC_NULLPTR_T
typedef __rcc_nullptr_t nullptr_t;
#endif
#define __STDC_VERSION_STDDEF_H__ __STDC_VERSION__
#define unreachable() __rcc_unreachable()
