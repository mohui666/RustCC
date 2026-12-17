#define va_start(ap,last) ((ap)=__rcc_va())
#define va_arg(ap,type) (*(type *)(((ap)-=8)+8))
#define va_end(ap) ((void)0)
