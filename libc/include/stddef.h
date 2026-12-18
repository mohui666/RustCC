#define NULL ((void*)0)
#define offsetof(t,n) __rcc_offset(t,n)
#if __STDC_VERSION__ >= 202311L && !defined(__RCC_NULLPTR_T)
#define __RCC_NULLPTR_T
typedef __rcc_nullptr_t nullptr_t;
#endif
