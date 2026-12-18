__rcc_import "fenv";
#ifndef __RCC_FENV
#define __RCC_FENV
#define __STDC_VERSION_FENV_H__ __STDC_VERSION__
#define FE_INVALID 1
#define FE_DIVBYZERO 4
#define FE_OVERFLOW 8
#define FE_UNDERFLOW 16
#define FE_INEXACT 32
#define FE_ALL_EXCEPT 61
#define FE_TONEAREST 0
#define FE_DOWNWARD 8192
#define FE_UPWARD 16384
#define FE_TOWARDZERO 24576
#define FE_DFL_ENV ((const fenv_t *)-1)
#define FE_DFL_MODE ((const femode_t *)-1)
#endif
