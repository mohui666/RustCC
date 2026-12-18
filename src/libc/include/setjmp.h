__rcc_import "setjmp";
#define setjmp(b) ((int)__save(b))
#define longjmp(b,v) ((void)__restore(b,v))
#define __STDC_VERSION_SETJMP_H__ __STDC_VERSION__
