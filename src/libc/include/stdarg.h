#define va_start(ap,last) ((ap)=__rcc_va())
#define va_arg(ap,type) (*(type *)(((ap)-=8)+8))
#define va_end(ap) ((void)0)
#if __STDC_VERSION__ >= 199901L
#define va_copy(dest,src) ((dest)=(src))
#endif
