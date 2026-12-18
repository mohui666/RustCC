__rcc_import "stdarg";
#define va_start(ap,...) ((ap)=__rcc_va())
#define __STDC_VERSION_STDARG_H__ __STDC_VERSION__
#define va_end(ap) ((void)0)
#define va_arg(ap,type) __rcc_va_arg(((ap)-=8)+8,type)
#define va_copy(dest,src) ((dest)=(src))
