__rcc_import "stdbit";
#ifndef __RCC_STDBIT
#define __RCC_STDBIT
#define __STDC_VERSION_STDBIT_H__ __STDC_VERSION__
#define __STDC_ENDIAN_LITTLE__ 1234
#define __STDC_ENDIAN_BIG__ 4321
#define __STDC_ENDIAN_NATIVE__ __STDC_ENDIAN_LITTLE__
#define stdc_leading_zeros(x) __rcc_bitop((x),0)
#define stdc_leading_ones(x) __rcc_bitop((x),1)
#define stdc_trailing_zeros(x) __rcc_bitop((x),2)
#define stdc_trailing_ones(x) __rcc_bitop((x),3)
#define stdc_first_leading_zero(x) __rcc_bitop((x),4)
#define stdc_first_leading_one(x) __rcc_bitop((x),5)
#define stdc_first_trailing_zero(x) __rcc_bitop((x),6)
#define stdc_first_trailing_one(x) __rcc_bitop((x),7)
#define stdc_count_zeros(x) __rcc_bitop((x),8)
#define stdc_count_ones(x) __rcc_bitop((x),9)
#define stdc_has_single_bit(x) __rcc_bitop((x),10)
#define stdc_bit_width(x) __rcc_bitop((x),11)
#define stdc_bit_floor(x) __rcc_bitop((x),12)
#define stdc_bit_ceil(x) __rcc_bitop((x),13)
#endif
