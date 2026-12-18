#ifndef __RCC_STDCKDINT
#define __RCC_STDCKDINT
#define __STDC_VERSION_STDCKDINT_H__ __STDC_VERSION__
#define ckd_add(r,a,b) __rcc_checked((r),(a),(b),0)
#define ckd_sub(r,a,b) __rcc_checked((r),(a),(b),1)
#define ckd_mul(r,a,b) __rcc_checked((r),(a),(b),2)
#endif
