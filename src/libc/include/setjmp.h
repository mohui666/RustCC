__rcc_import "setjmp";
#define setjmp(b) ((int)__save(b))
#define longjmp(b,v) ((void)__restore(b,v))
