__rcc_import "complex";
#define __STDC_VERSION_COMPLEX_H__ __STDC_VERSION__
#define complex _Complex
#define _Complex_I (__rcc_cmplxf(0.0f,1.0f))
#define I _Complex_I
#define CMPLX(x,y) __rcc_cmplx((x),(y))
#define CMPLXF(x,y) __rcc_cmplxf((x),(y))
#define CMPLXL(x,y) __rcc_cmplxl((x),(y))
