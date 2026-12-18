/* RustCC runtime. Each marked function is compiled on demand.
   OS calls, stack argument traversal and nonlocal jumps use compiler primitives.
   Allocator headers hold a 16-byte multiple with three low flags (live,
   independently mapped, last in pool) and the distance to the previous
   header. A free fragment also needs room for two list pointers. */
typedef unsigned long size_t;
typedef long double max_align_t;
typedef float float_t;
typedef double double_t;
typedef long ptrdiff_t;
typedef int wchar_t;
typedef unsigned int wint_t;
typedef unsigned long wctype_t;
typedef unsigned long wctrans_t;
typedef unsigned long mbstate_t;
typedef unsigned int fenv_t,fexcept_t,femode_t;
typedef struct {long long quot,rem;} lldiv_t;
typedef struct {long quot,rem;} imaxdiv_t;
typedef long time_t;
typedef long clock_t;
typedef int sig_atomic_t;
typedef enum {memory_order_relaxed, memory_order_consume, memory_order_acquire,
    memory_order_release, memory_order_acq_rel, memory_order_seq_cst} memory_order;
typedef struct { _Atomic bool __state; } atomic_flag;
typedef struct { _Atomic int state; } once_flag;
typedef char *va_list;
typedef long fpos_t;
typedef long jmp_buf[8];
typedef void (*__handler)(int);
typedef void (*__callback)(void);
typedef int (*__cmp)(const void *, const void *);
typedef struct { int quot, rem; } div_t;
typedef struct { long quot, rem; } ldiv_t;
typedef struct __file {
    int fd,flags,mode,eof,bad,push,orientation,utf8,temp,owned;
    char *path,*buffer;
    size_t capacity,pos,end,used;
    _Atomic unsigned long owner;
    unsigned depth;
    struct __file *next;
} FILE;
struct tm { int tm_sec,tm_min,tm_hour,tm_mday,tm_mon,tm_year,tm_wday,tm_yday,tm_isdst; };
struct lconv {
    char *decimal_point,*thousands_sep,*grouping,*int_curr_symbol,*currency_symbol;
    char *mon_decimal_point,*mon_thousands_sep,*mon_grouping,*positive_sign,*negative_sign;
    char int_frac_digits,frac_digits,p_cs_precedes,p_sep_by_space,n_cs_precedes;
    char n_sep_by_space,p_sign_posn,n_sign_posn;
    char int_p_cs_precedes,int_p_sep_by_space,int_n_cs_precedes,int_n_sep_by_space;
    char int_p_sign_posn,int_n_sign_posn;
};
thread_local int __rcc_errno;
int __rcc_utf8;
_Atomic int __heap_lock;
FILE __in, __out={1,1}, __err={2,1,2};
FILE *__streams;
_Atomic int __streams_lock;
char __input_buffer[1024],__output_buffer[1024];
unsigned __seed=1;
__handler __signals[32];
struct __actions {__callback slots[32],*more;size_t count,capacity;_Atomic int lock;};
struct __actions __normal,__quick;
struct __alloc { size_t n,prev; };
struct __links { struct __alloc *prev,*next; };
struct __alloc *__arena,*__top,*__bins[32];
unsigned __available;
struct tm __calendar;
struct lconv __locale;
_Atomic unsigned __tmpnum;
char __tmpname[1024];
char __datebuf[80];
/* threads.h */
typedef unsigned long thrd_t,tss_t;
typedef int (*thrd_start_t)(void *);
typedef void (*tss_dtor_t)(void *);
typedef enum {mtx_plain=0,mtx_recursive=1,mtx_timed=2} __mutex_type;
typedef enum {thrd_success,thrd_nomem,thrd_timedout,thrd_busy,thrd_error} __thread_status;
typedef struct { _Atomic thrd_t owner; int type; unsigned depth; } mtx_t;
struct __waiter {struct __waiter *next;_Atomic int waiting;};
typedef struct { _Atomic int lock;struct __waiter *first,*last; } cnd_t;
struct __tls {struct __tls *next;size_t size,offset;};
struct __tls *__templates;
size_t __tls_bytes,__tls_align=16;
struct __value {tss_t key;void *ptr;};
struct __thread {
    void *tls;
    _Atomic int state,running;
    _Atomic thrd_t token;
    thrd_start_t start;
    void *arg,*stack;
    int result;
    unsigned fp;
    long context[6];
    struct __thread *next;
    struct __value *values;
    size_t count;
};
struct __thread __primary={0,1,1,16};
_Atomic int __live=1;
_Atomic int __keys_lock,__tasks_lock;
struct __key { tss_t token; tss_dtor_t dtor; };
struct __key *__keys;
unsigned __nkeys;
unsigned long __generation,__thread_id=16;
/*@*/
int isupper(int c){return (unsigned)c-'A'<26;}
/*@*/
int islower(int c){return (unsigned)c-'a'<26;}
/*@*/
int isalpha(int c){return ((unsigned)c|32)-'a'<26;}
/*@*/
int isdigit(int c){return (unsigned)c-'0'<10;}
/*@*/
int isalnum(int c){return isdigit(c)||isalpha(c);}
/*@*/
int isspace(int c){return c==' '||(unsigned)c-9<5;}
/*@*/
int iscntrl(int c){return (c>=0&&c<32)||c==127;}
/*@*/
int isgraph(int c){return (unsigned)c-33<94;}
/*@*/
int isprint(int c){return (unsigned)c-32<95;}
/*@*/
int ispunct(int c){return isgraph(c)&&!isalnum(c);}
/*@*/
int isxdigit(int c){return isdigit(c)||((unsigned)c|32)-'a'<6;}
/*@*/
int toupper(int c){return islower(c)?c-32:c;}
/*@*/
int tolower(int c){return isupper(c)?c+32:c;}
/*@*/
void *memcpy(void *dst,const void *src,size_t n){return __rcc_bytes_copy(dst,src,n);}
/*@*/
void *memmove(void *dst,const void *src,size_t n){return __rcc_bytes_move(dst,src,n);}
/*@*/
void *memset(void *dst,int ch,size_t n){return __rcc_bytes_fill(dst,ch,n);}
/*@*/
int memcmp(const void *a,const void *b,size_t n){return __rcc_bytes_compare(a,b,n);}
/*@*/
void *memchr(const void *s,int c,size_t n){return __rcc_bytes_find(s,c,n);}
/*@*/
size_t strlen(const char *s){return __rcc_bytes_length(s);}
/*@*/
char *strcpy(char *p,const char *s){char *d=p;while((*d++=*s++)!=0){}return p;}
/*@*/
char *strncpy(char *p,const char *s,size_t n){char *d=p;while(n--){*d++=*s;if(*s)s++;}return p;}
/*@*/
char *strcat(char *p,const char *s){strcpy(p+strlen(p),s);return p;}
/*@*/
char *strncat(char *p,const char *s,size_t n){char *d=p+strlen(p);while(n--&&*s)*d++=*s++;*d=0;return p;}
/*@*/
int strcmp(const char *p,const char *q){while(*p&&*p==*q){p++;q++;}return (unsigned char)*p-(unsigned char)*q;}
/*@*/
int strncmp(const char *p,const char *q,size_t n){while(n&&*p&&*p==*q){p++;q++;n--;}return n?(unsigned char)*p-(unsigned char)*q:0;}
/*@*/
int strcoll(const char *p,const char *q){return strcmp(p,q);}
/*@*/
size_t strxfrm(char *p,const char *s,size_t n){if(n)strncpy(p,s,n);return strlen(s);}
/*@*/
char *strchr(const char *s,int c){while(*s&&*s!=(char)c)s++;return *s==(char)c?(char *)s:(char *)0;}
/*@*/
char *strrchr(const char *s,int c){char *p=0;do{if(*s==(char)c)p=(char *)s;}while(*s++);return p;}
/*@*/
size_t strspn(const char *s,const char *set){size_t n=0;while(s[n]&&strchr(set,s[n]))n++;return n;}
/*@*/
size_t strcspn(const char *s,const char *set){size_t n=0;while(s[n]&&!strchr(set,s[n]))n++;return n;}
/*@*/
char *strpbrk(const char *s,const char *set){s+=strcspn(s,set);return *s?(char *)s:(char *)0;}
/*@*/
char *strstr(const char *s,const char *p){size_t n=strlen(p);if(!n)return (char *)s;while(*s){if(!strncmp(s,p,n))return (char *)s;s++;}return 0;}
/*@*/
char *strtok(char *s,const char *sep){
    static char *next;char *p;
    if(s)next=s;
    if(!next)return 0;
    p=next+strspn(next,sep);if(!*p){next=0;return 0;}
    next=p+strcspn(p,sep);if(*next)*next++=0;
    return p;
}
/*@*/
char *strerror(int n){if(n==0)return "Success";if(n==33)return "Domain error";if(n==34)return "Range error";if(n==2)return "No such file";return "Unknown error";}
/*@*/
unsigned __rcc_bin(size_t n){
    unsigned b;
    if(n<=256)return (unsigned)(n>>4)-2;
    b=15;
    if(n>=65536){n>>=8;b+=8;}
    if(n>=4096){n>>=4;b+=4;}
    if(n>=1024){n>>=2;b+=2;}
    return b+(n>=512);
}
/*@*/
void __rcc_push_free(struct __alloc *p){
    struct __links *links=(struct __links *)(p+1);
    unsigned i;
    if((p->n&4)&&!__top){__top=p;return;}
    i=__rcc_bin(p->n&~15UL);
    links->prev=0;
    links->next=__bins[i];
    if(links->next)((struct __links *)(links->next+1))->prev=p;
    __bins[i]=p;
    __available|=1U<<i;
}
/*@*/
void __rcc_pop_free(struct __alloc *p){
    struct __links *links=(struct __links *)(p+1);
    unsigned i;
    if(p==__top){__top=0;return;}
    if(links->next)((struct __links *)(links->next+1))->prev=links->prev;
    if(links->prev)((struct __links *)(links->prev+1))->next=links->next;
    else {
        i=__rcc_bin(p->n&~15UL);
        __bins[i]=links->next;
        if(!__bins[i])__available&=~(1U<<i);
    }
}
/*@*/
void __rcc_release(struct __alloc *p){
    struct __alloc *q;
    size_t n=p->n;
    if(n&2){__rcc_unmap((char *)p-p->prev,(n&~15UL)+p->prev);return;}
    n&=~1UL;
    if(!(n&4)){
        q=(struct __alloc *)((char *)p+n);
        if(!(q->n&1)){__rcc_pop_free(q);n+=q->n;}
    }
    if(p->prev){
        q=(struct __alloc *)((char *)p-p->prev);
        if(!(q->n&1)){__rcc_pop_free(q);n+=p->prev;p=q;}
    }
    if(!(n&4))((struct __alloc *)((char *)p+n))->prev=n;
    else if(!p->prev&&p!=__arena){__rcc_unmap(p,n&~15UL);return;}
    p->n=n;
    __rcc_push_free(p);
}
/*@*/
void __rcc_trim(struct __alloc *p,size_t need){
    size_t total=p->n&~15UL;
    struct __alloc *q;
    if(total-need<32){p->n|=1;return;}
    q=(struct __alloc *)((char *)p+need);
    q->n=(total-need)|(p->n&4);
    q->prev=need;
    p->n=need|1;
    __rcc_release(q);
}
/*@*/
size_t __rcc_padding(struct __alloc *p,size_t align){
    size_t pad=(0UL-(size_t)(p+1))&(align-1);
    if(pad==16)pad+=align;
    return pad;
}
/*@*/
void *__rcc_allocate(size_t n,size_t align){
    size_t need,pad=0,total;
    unsigned i,mask;
    struct __alloc *p=0,*q;
    if(n>0x7fffffffffffffffUL-align-32){__rcc_errno=12;return 0;}
    need=n>16?((n+31)&~15UL):32;
    if(need>131072||align>4096){
        total=need+align-16;
        p=(struct __alloc *)__rcc_map(total);
        if(p){
            pad=(0UL-(size_t)(p+1))&(align-1);
            p=(struct __alloc *)((char *)p+pad);
            p->prev=pad;p->n=(total-pad)|3;
            return p+1;
        }
    }
    if(__available){
        i=__rcc_bin(need);
        mask=__available>>i;
        while(mask){
            if(mask&1){
                for(p=__bins[i];p;p=((struct __links *)(p+1))->next){
                    pad=align==16?0:__rcc_padding(p,align);
                    if((p->n&~15UL)>=need+pad)break;
                }
                if(p)break;
            }
            i++;mask>>=1;
        }
    }
    if(!p&&__top){
        pad=align==16?0:__rcc_padding(__top,align);
        if((__top->n&~15UL)>=need+pad)p=__top;
    }
    if(p)__rcc_pop_free(p);
    else {
        if(!__arena){
            p=(struct __alloc *)__heap();
            total=__rcc_heap_extent(p);
            if(!p||total<32){__rcc_errno=12;return 0;}
            __arena=p;
        }else{
            total=524288;
            p=(struct __alloc *)__rcc_map(total);
            if(!p){__rcc_errno=12;return 0;}
        }
        p->prev=0;p->n=total|4;
        pad=align==16?0:__rcc_padding(p,align);
        if(need+pad>total){__rcc_release(p);__rcc_errno=12;return 0;}
    }
    if(pad){
        q=(struct __alloc *)((char *)p+pad);
        q->n=p->n-pad;q->prev=pad;
        p->n=pad;__rcc_push_free(p);
        p=q;
        if(!(p->n&4))((struct __alloc *)((char *)p+p->n))->prev=p->n;
    }
    __rcc_trim(p,need);
    return p+1;
}
/*@*/
void __rcc_lock_heap(void){while(__rcc_atomic_exchange(&__heap_lock,1))__rcc_yield();}
/*@*/
void *malloc(size_t n){
    void *ptr;
    __rcc_lock_heap();ptr=__rcc_allocate(n,16);__heap_lock=0;
    return ptr;
}
/*@*/
void free(void *ptr){
    if(!ptr)return;
    __rcc_lock_heap();__rcc_release((struct __alloc *)ptr-1);__heap_lock=0;
}
/*@*/
void *calloc(size_t n,size_t size){
    void *p;
    if(size&&n>~0UL/size){__rcc_errno=12;return 0;}
    p=malloc(n*size);if(p)memset(p,0,n*size);return p;
}
/*@*/
void *realloc(void *ptr,size_t n){
    struct __alloc *p,*q;
    size_t total,need;
    void *copy;
    if(!ptr)return malloc(n);
    if(!n){free(ptr);return 0;}
    if(n>0x7fffffffffffffffUL-32){__rcc_errno=12;return 0;}
    need=n>16?((n+31)&~15UL):32;
    p=(struct __alloc *)ptr-1;
    total=p->n&~15UL;
    if(p->n&2){
        if(total>=need)return ptr;
    }else{
        __rcc_lock_heap();
        if(total<need&&!(p->n&4)){
            q=(struct __alloc *)((char *)p+total);
            if(!(q->n&1)&&total+(q->n&~15UL)>=need){
                __rcc_pop_free(q);p->n+=q->n;total=p->n&~15UL;
                if(!(p->n&4))((struct __alloc *)((char *)p+total))->prev=total;
            }
        }
        if(total>=need){__rcc_trim(p,need);__heap_lock=0;return ptr;}
        __heap_lock=0;
    }
    copy=malloc(n);
    if(copy){memcpy(copy,ptr,total-16);free(ptr);}
    return copy;
}
/*@*/
void qsort(void *base,size_t count,size_t width,__cmp cmp){
    unsigned char *p=base,tmp;size_t gap,i,j,k;
    for(gap=count/2;gap;gap/=2)for(i=gap;i<count;i++){
        for(j=i;j>=gap&&cmp(p+(j-gap)*width,p+j*width)>0;j-=gap){
            for(k=0;k<width;k++){
                tmp=p[(j-gap)*width+k];p[(j-gap)*width+k]=p[j*width+k];p[j*width+k]=tmp;
            }
        }
    }
}
/*@*/
void *bsearch(const void *key,const void *base,size_t n,size_t width,__cmp cmp){
    const char *p=base;size_t mid;int c;
    while(n){mid=n/2;c=cmp(key,p+mid*width);if(!c)return (void *)(p+mid*width);
        if(c<0)n=mid;else{p+=(mid+1)*width;n-=mid+1;}}
    return 0;
}
/*@*/
int abs(int v){return v<0?-v:v;}
/*@*/
long labs(long v){return v<0?-v:v;}
/*@*/
div_t div(int a,int b){div_t d;d.quot=a/b;d.rem=a%b;return d;}
/*@*/
ldiv_t ldiv(long a,long b){ldiv_t d;d.quot=a/b;d.rem=a%b;return d;}
/*@*/
void srand(unsigned seed){__seed=seed;}
/*@*/
int rand(void){__seed=__seed*1103515245U+12345U;return (__seed>>1)&2147483647;}
/*@*/
unsigned long __parse_int(const char *s,char **end,int base,int sign){
    const char *p=s,*start;unsigned long value=0,max;int d,neg=0,overflow=0;
    while(isspace(*p))p++;
    if(*p=='+'||*p=='-')neg=*p++=='-';
    if((!base||base==16)&&p[0]=='0'&&tolower(p[1])=='x'&&isxdigit(p[2])){base=16;p+=2;}
    if((!base||base==2)&&p[0]=='0'&&tolower(p[1])=='b'&&(p[2]=='0'||p[2]=='1')){base=2;p+=2;}
    if(!base)base=*p=='0'?8:10;
    max=sign?(neg?9223372036854775808UL:9223372036854775807UL):~0UL;
    start=p;
    while(isalnum(*p)){
        d=isdigit(*p)?*p-'0':tolower(*p)-'a'+10;
        if(d>=base)break;
        if(value>(max-d)/base)overflow=1;
        value=value*base+d;p++;
    }
    if(end)*end=(char *)(p==start?s:p);
    if(overflow){__rcc_errno=34;value=max;}
    return neg&&(!overflow||sign)?-value:value;
}
/*@*/
unsigned long strtoul(const char *s,char **end,int base){return __parse_int(s,end,base,0);}
/*@*/
long strtol(const char *s,char **end,int base){return (long)__parse_int(s,end,base,1);}
/*@*/
int atoi(const char *s){return (int)strtol(s,0,10);}
/*@*/
long atol(const char *s){return strtol(s,0,10);}
/*@*/
double __rcc_pack(int sign,int single,int exp,unsigned long r,int guard,int sticky,int mode){
    int increment,precision=single?24:53,bias=single?127:1023;
    unsigned long mask;
    union {double d;unsigned long u;} out;
    union {float f;unsigned u;} small;
    increment=mode==0?guard&&(sticky||(r&1UL)):mode==8192?sign:mode==16384?!sign:0;
    if(guard||sticky){
        if(increment)r++;
        feraiseexcept(32);
    }
    mask=1UL<<(precision-1);
    if(r==mask*2){r>>=1;exp++;}
    if(exp>bias){
        __rcc_errno=34;feraiseexcept(40);
        if(mode==24576||(mode==8192&&!sign)||(mode==16384&&sign)){
            exp=bias;r=mask*2-1;
        }else return sign?-__rcc_inf:__rcc_inf;
    }
    if(r<mask){
        if(guard||sticky){__rcc_errno=34;feraiseexcept(16);}
        exp=-bias;
    }else if(exp<1-bias)exp=1-bias;
    r=(r&(mask-1))|((unsigned long)(exp+bias)<<(precision-1));
    if(single){small.u=(unsigned)r|((unsigned)sign<<31);return small.f;}
    out.u=r|((unsigned long)sign<<63);return out.d;
}
/*@*/
unsigned long __rcc_scaled(unsigned long x,int power,unsigned long *tail){
    const unsigned long *table=__rcc_power_table;
    int index=(power+352)>>4;
    unsigned long a=table[index],b=table[44+(power&15)],c=table[60+index];
    unsigned long hi=__rcc_mul_high(a,b),lo=a*b,p;
    p=lo+__rcc_mul_high(c,b);hi+=p<lo;
    if(!(hi>>63)){hi=(hi<<1)|(p>>63);p<<=1;}
    lo=x*hi;
    *tail=lo+__rcc_mul_high(x,p);
    return __rcc_mul_high(x,hi)+(*tail<lo);
}
/*@*/
int __rcc_accum(unsigned *a,int n,unsigned mul,unsigned add){
    unsigned long c=add;
    int i;
    for(i=0;i<n;i++){c+=(unsigned long)a[i]*mul;a[i]=c;c>>=32;}
    if(c)a[n++]=(unsigned)c;
    return n;
}
/*@*/
int __rcc_scale(unsigned *a,int n,int shift){
    int k=shift/32,i;unsigned s=shift%32;
    if(k){
        for(i=n-1;i>=0;i--)a[i+k]=a[i];
        for(i=0;i<k;i++)a[i]=0;
        n+=k;
    }
    if(s)n=__rcc_accum(a,n,1U<<s,0);
    return n;
}
/*@*/
int __rcc_figures(const unsigned *a,int n){
    int bits=(n-1)*32;unsigned v=a[n-1];
    while(v){bits++;v>>=1;}
    return bits;
}
/*@*/
int __rcc_at_least(const unsigned *a,int n,const unsigned *b,int m){
    if(n!=m)return n>m;
    while(n){n--;if(a[n]!=b[n])return a[n]>b[n];}
    return 1;
}
/*@*/
int __rcc_subtract(unsigned *a,int n,const unsigned *b,int m){
    int i;unsigned long c=0;
    for(i=0;i<n;i++){
        c=(unsigned long)a[i]-c-(i<m?b[i]:0U);
        a[i]=c;c>>=63;
    }
    while(n&&a[n-1]==0)n--;
    return n;
}
/*@*/
int __rcc_prefix(const char *s,const char *lower){
    while(*lower)if((*s++|32)!=*lower++)return 0;
    return 1;
}
/*@*/
unsigned long __rcc_nan_tag(const char *s,size_t n){
    unsigned long value=0;
    unsigned base=10,d;
    if(n&&s[0]=='0'){
        base=8;
        if(n>2&&((s[1]|32)=='x'||(s[1]|32)=='b')){
            base=(s[1]|32)=='x'?16:2;
            s+=2;n-=2;
        }
    }
    while(n--){
        d=(unsigned)*s-'0';
        if(d>=10)d=(*s|32)-'a'+10;
        if(d>=base)return 0;
        value=value*base+d;s++;
    }
    return value;
}
/*@*/
double __rcc_quiet_nan(unsigned long payload,int single){
    union {double d;unsigned long u;} v;
    if(single)payload=(payload&0x3fffffUL)<<29;
    v.u=0x7ff8000000000000UL|(payload&0x7ffffffffffffUL);
    return v.d;
}
/*@*/
double __rcc_read_float(const char *s,char **end,int single){
    const char *p=s,*mark,*tag;
    int sign=0,hex=0,i,n=0,m=1,have=0,point=0,kept=0,sticky=0,guard=0;
    int power=0,shift=0,exp=0,minus=0,d,mode=fegetround(),count;
    unsigned long r=0,mantissa=0,scaled,tail,half,low;
    int top,drop;
    double value;
    unsigned num[128],den[128];
    while(isspace(*p))p++;
    if(*p=='+'||*p=='-')sign=*p++=='-';
    if((*p|32)=='i'&&__rcc_prefix(p+1,"nf")){
        p+=3;
        if(__rcc_prefix(p,"inity"))p+=5;
        if(end)*end=(char *)p;
        return sign?-__rcc_inf:__rcc_inf;
    }
    if((*p|32)=='n'&&__rcc_prefix(p+1,"an")){
        p+=3;value=__rcc_nan;
        if(*p=='('){
            tag=mark=p+1;
            while(isalnum(*mark)||*mark=='_')mark++;
            if(*mark==')'){
                value=__rcc_quiet_nan(__rcc_nan_tag(tag,mark-tag),single);
                p=mark+1;
            }
        }
        if(end)*end=(char *)p;
        return sign?-value:value;
    }
    if(*p=='0'&&(p[1]|32)=='x'&&(isxdigit(p[2])||(p[2]=='.'&&isxdigit(p[3])))){
        hex=1;p+=2;
    }
    while(*p){
        if(!point&&*p=='.'){point=1;p++;continue;}
        if((unsigned)(*p-'0')<10)d=*p-'0';
        else if(hex&&isxdigit(*p))d=(*p|32)-'a'+10;
        else break;
        p++;have=1;
        if(point)power-=hex?4:1;
        if(!kept&&!d)continue;
        if(!hex&&kept<19){
            mantissa=mantissa*10+d;kept++;
        }else if(kept<(hex?18:800)){
            if(!hex&&kept==19){
                num[0]=mantissa;num[1]=mantissa>>32;n=num[1]?2:1;
            }
            n=__rcc_accum(num,n,hex?16:10,d);
            kept++;
        }else{
            power+=hex?4:1;
            sticky|=d!=0;
        }
    }
    if(have&&(*p|32)==(hex?'p':'e')){
        mark=p++;if(*p=='-'||*p=='+')minus=*p++=='-';
        if((unsigned)(*p-'0')>=10)p=mark;
        else{
            while((unsigned)(*p-'0')<10){if(exp<10000000)exp=exp*10+(*p-'0');p++;}
            power+=minus?-exp:exp;
        }
    }
    if(end)*end=(char *)(have?p:s);
    if(!have)return 0;
    if(!kept)return sign?-0.0:0.0;
    if(!hex&&kept<=19){
        if(!power&&mantissa<=(single?0xffffffUL:0x1fffffffffffffUL))
            return sign?-(double)mantissa:(double)mantissa;
        if(!mode&&power>=-350&&power<=350){
            shift=__rcc_leading_zeros(mantissa);
            scaled=__rcc_scaled(mantissa<<shift,power,&low);
            top=(scaled>>63)?63:62;
            drop=top-(single?23:52);
            exp=((power*217706)>>16)+1-shift+top;
            if(exp<(single?-126:-1022))drop+=(single?-126:-1022)-exp;
            if(drop>63)drop=63;
            half=1UL<<(drop-1);
            tail=scaled&((half<<1)-1);
            if(exp>=(single?-149:-1074)&&exp<=(single?127:1023)&&low+65536UL>=low&&
                (low||tail!=half)){
                return __rcc_pack(sign,single,exp,scaled>>drop,tail>=half,tail!=0||low!=0,0);
            }
        }
        num[0]=mantissa;num[1]=mantissa>>32;n=num[1]?2:1;
    }
    if((!hex&&power+kept>310)||(hex&&power>1024))
        return __rcc_pack(sign,single,2048,0,0,1,mode);
    if((!hex&&power+kept< -325)||(hex&&power< -1200))
        return __rcc_pack(sign,single,-2048,0,0,1,mode);
    den[0]=1;
    if(!hex){
        d=power<0?-power:power;
        while(d){
            unsigned factor=1;
            for(i=0;i<13&&d;i++,d--)factor*=5;
            if(power<0)m=__rcc_accum(den,m,factor,0);
            else n=__rcc_accum(num,n,factor,0);
        }
    }
    shift=__rcc_figures(num,n)-__rcc_figures(den,m);
    if(shift<0)n=__rcc_scale(num,n,-shift);
    else m=__rcc_scale(den,m,shift);
    if(!__rcc_at_least(num,n,den,m)){
        n=__rcc_accum(num,n,2,0);shift--;
    }
    exp=power+shift;
    count=single?24:53;
    if(exp<(single?-126:-1022))count+=exp+(single?126:1022);
    if(count<0)sticky=1;
    else{
        for(i=0;i<count;i++){
            r<<=1;
            if(__rcc_at_least(num,n,den,m)){r++;n=__rcc_subtract(num,n,den,m);}
            n=__rcc_accum(num,n,2,0);
        }
        if(__rcc_at_least(num,n,den,m)){guard=1;n=__rcc_subtract(num,n,den,m);}
        sticky|=n!=0;
    }
    return __rcc_pack(sign,single,exp,r,guard,sticky,mode);
}
/*@*/
double strtod(const char *s,char **end){return __rcc_read_float(s,end,0);}
/*@*/
double atof(const char *s){return strtod(s,0);}
/*@*/
int mblen(const char *s,size_t n){return mbtowc(0,s,n);}
/*@*/
int mbtowc(wchar_t *wc,const char *s,size_t n){
    mbstate_t st=0;
    size_t k=__rcc_decode(wc,s,n,&st,__rcc_utf8);
    return k>4?-1:(int)k;
}
/*@*/
int wctomb(char *s,wchar_t wc){if(!s)return 0;return (int)__rcc_encode(s,wc,__rcc_utf8);}
/*@*/
size_t mbstowcs(wchar_t *s,const char *p,size_t n){mbstate_t state=0;return mbsrtowcs(s,&p,n,&state);}
/*@*/
size_t wcstombs(char *s,const wchar_t *p,size_t n){mbstate_t state=0;return wcsrtombs(s,&p,n,&state);}
/*@*/
char *setlocale(int category,const char *name){
    int utf8;
    if(category<0||category>5)return 0;
    if(name){
        utf8=!*name||!strcmp(name,"C.UTF-8")||!strcmp(name,"C.utf8");
        if(!utf8&&strcmp(name,"C")&&strcmp(name,"POSIX"))return 0;
        if(!category||category==2)__rcc_utf8=utf8;
    }
    return (!category||category==2)&&__rcc_utf8?"C.UTF-8":"C";
}
/*@*/
struct lconv *localeconv(void){
    __locale.decimal_point=".";
    __locale.thousands_sep=__locale.grouping=__locale.int_curr_symbol=__locale.currency_symbol="";
    __locale.mon_decimal_point=__locale.mon_thousands_sep=__locale.mon_grouping="";
    __locale.positive_sign=__locale.negative_sign="";
    memset(&__locale.int_frac_digits,127,14);return &__locale;
}
/*@*/
int __rcc_register(struct __actions *a,__callback fn){
    size_t n;
    __callback *p;
    __rcc_lock(&a->lock);
    n=a->count;
    if(n<32)a->slots[n]=fn;
    else{
        if(n-32==a->capacity){
            size_t cap=a->capacity?a->capacity*2:32;
            if(cap>~0UL/sizeof(*p)||(p=realloc(a->more,cap*sizeof(*p)))==0){
                a->lock=0;return 1;
            }
            a->more=p;a->capacity=cap;
        }
        a->more[n-32]=fn;
    }
    a->count=n+1;
    a->lock=0;
    return 0;
}
/*@*/
void __rcc_run_actions(struct __actions *a){
    for(;;){
        size_t n;
        __callback fn;
        __rcc_lock(&a->lock);
        if(!a->count){a->lock=0;return;}
        n=--a->count;
        fn=n<32?a->slots[n]:a->more[n-32];
        a->lock=0;
        fn();
    }
}
/*@*/
int atexit(__callback callback){return __rcc_register(&__normal,callback);}
/*@*/
void __rcc_finish(void){
    __rcc_run_actions(&__normal);
    __rcc_close_files();
}
/*@*/
[[noreturn]] void exit(int status){__rcc_finish();__exit(status);}
/*@*/
[[noreturn]] void abort(void){raise(6);__exit(134);}
/*@*/
char *getenv(const char *name){
    char **v=(char **)__env();
    size_t n=strlen(name);
    if(v&&n)while(*v){if(strncmp(*v,name,n)==0&&(*v)[n]=='=')return *v+n+1;v++;}
    return 0;
}
/*@*/
int system(const char *s){return (int)__shell(s);}
/*@*/
__handler signal(int n,__handler handler){
    __handler prev;
    if(n<=0||n>=32)return (__handler)-1;
    prev=__signals[n];__signals[n]=handler;return prev;
}
/*@*/
int raise(int n){
    __handler h;
    if(n<=0||n>=32)return 1;
    h=__signals[n];if(!h)__exit(128+n);
    if(h!=(__handler)1){__signals[n]=0;h(n);}return 0;
}
/*@*/
[[noreturn]] void longjmp(jmp_buf buf,int val){__restore(buf,val);}
/*@*/
void __assert_fail(char *text,char *file,int line){fprintf(&__err,"%s:%d: assertion failed: %s\n",file,line,text);fflush(&__err);abort();}
/*@*/
int __rcc_ftry(FILE *f){
    unsigned long id=__rcc_thread_id(),zero=0;
    if(f->owner!=id&&!__rcc_atomic_compare(&f->owner,&zero,id))return 0;
    ++f->depth;return 1;
}
/*@*/
void __rcc_flock(FILE *f){
    if(f)while(!__rcc_ftry(f))__rcc_yield();
}
/*@*/
void __rcc_funlock(FILE *f){if(f&&!--f->depth)f->owner=0;}
/*@*/
void __rcc_prepare(FILE *f){
    unsigned long scratch[16];
    if(f->mode==2||f->capacity)return;
    f->mode=__rcc_terminal(f->fd,scratch)==0;
    if(f==&__in)f->buffer=__input_buffer;
    else if(f==&__out)f->buffer=__output_buffer;
    else if(f==&__err){f->mode=2;return;}
    else f->buffer=(char *)(f+1);
    f->capacity=1024;
}
/*@*/
size_t __rcc_send(FILE *f,const char *p,size_t n){
    size_t sent=0;
    while(sent<n){
        long k=__write(f->fd,p+sent,n-sent);
        if(k==-4)continue;
        if(k<=0){f->bad=1;__rcc_errno=k<0?-k:5;break;}
        sent+=k;
    }
    return sent;
}
/*@*/
int __rcc_drain(FILE *f){
    size_t sent;
    if(!f->used)return 0;
    sent=__rcc_send(f,f->buffer,f->used);
    f->used-=sent;
    if(!f->used)return 0;
    if(sent)memmove(f->buffer,f->buffer+sent,f->used);
    return -1;
}
/*@*/
int __rcc_flush_one(FILE *f,int line){
    int status=0;
    if(line){
        if(!__rcc_ftry(f))return 0;
    }else __rcc_flock(f);
    if(!line||f->mode==1)status=__rcc_drain(f);
    __rcc_funlock(f);return status;
}
/*@*/
int __rcc_flush_all(int line){
    FILE *p;
    int status=0;
    if(line){
        if(__rcc_atomic_exchange(&__streams_lock,1))return 0;
    }else __rcc_lock(&__streams_lock);
    if(__rcc_flush_one(&__out,line)<0)status=-1;
    if(__rcc_flush_one(&__err,line)<0)status=-1;
    if(__rcc_flush_one(&__in,line)<0)status=-1;
    for(p=__streams;p;p=p->next)if(__rcc_flush_one(p,line)<0)status=-1;
    __streams_lock=0;return status;
}
/*@*/
int fflush(FILE *f){return f?__rcc_flush_one(f,0):__rcc_flush_all(0);}
/*@*/
int __rcc_pushed(FILE *f){
    unsigned c;
    if(!f->push)return 0;
    c=f->push-1;
    if(f->orientation<=0||c<128)return 1;
    return c<2048?2:c<65536?3:4;
}
/*@*/
long __rcc_unread(FILE *f){return f->end-f->pos+__rcc_pushed(f);}
/*@*/
size_t __rcc_output(FILE *f,const char *s,size_t len){
    size_t done=0,flush=0,k;
    long pending;
    if(!f->orientation)f->orientation=-1;
    if(!(f->flags&3)){f->bad=1;__rcc_errno=9;return 0;}
    if(f->end||f->push){
        pending=__rcc_unread(f);
        if(pending&&__seek(f->fd,-pending,1)<0){f->bad=1;return 0;}
        f->end=f->pos=f->push=0;
    }
    __rcc_prepare(f);
    if(!f->capacity)return __rcc_send(f,s,len);
    if(f->mode==1){
        flush=len;
        while(flush&&s[flush-1]!='\n')--flush;
    }
    while(done<len){
        size_t n=len-done;
        if(!f->used&&n>=f->capacity){
            k=n-n%f->capacity;
            done+=__rcc_send(f,s+done,k);
            if(done!=(len-n)+k)break;
            continue;
        }
        k=f->capacity-f->used;
        if(k>n)k=n;
        if(done<flush&&k>flush-done)k=flush-done;
        if(k==1)f->buffer[f->used]=s[done];
        else if(k)memcpy(f->buffer+f->used,s+done,k);
        f->used+=k;done+=k;
        if((f->used==f->capacity||done==flush)&&__rcc_drain(f)<0){
            if(k)done-=k;
            break;
        }
    }
    return done;
}
/*@*/
size_t fwrite(const void *ptr,size_t width,size_t n,FILE *f){
    size_t done;
    if(!width||!n)return 0;
    __rcc_flock(f);
    if(n>~0UL/width){f->bad=1;done=0;}
    else done=__rcc_output(f,ptr,width*n);
    __rcc_funlock(f);
    return done/width;
}
/*@*/
size_t __rcc_input(FILE *f,char *s,size_t len){
    size_t done=0,n;
    long r;
    if(!f->orientation)f->orientation=-1;
    if((f->flags&3)==1){f->bad=1;__rcc_errno=9;return 0;}
    if(f->used&&__rcc_drain(f)<0)return 0;
    if(f->push){*s=f->push-1;f->push=0;done++;}
    __rcc_prepare(f);
    while(done<len){
        n=len-done;
        if(f->pos<f->end){
            if(n>f->end-f->pos)n=f->end-f->pos;
            if(n==1)s[done]=f->buffer[f->pos];
            else memcpy(s+done,f->buffer+f->pos,n);
            f->pos+=n;done+=n;
            continue;
        }
        if(f->eof)break;
        if(f->mode)__rcc_flush_all(1);
        if(n<f->capacity)r=__read(f->fd,f->buffer,f->capacity);
        else r=__read(f->fd,s+done,n);
        if(r==-4)continue;
        if(!r){f->eof=1;break;}
        if(r<0){f->bad=1;__rcc_errno=-r;break;}
        if(n<f->capacity){f->pos=0;f->end=r;}
        else done+=r;
    }
    return done;
}
/*@*/
size_t fread(void *ptr,size_t width,size_t n,FILE *f){
    size_t done;
    if(!width||!n)return 0;
    __rcc_flock(f);
    if(n>~0UL/width){f->bad=1;done=0;}
    else done=__rcc_input(f,ptr,width*n);
    __rcc_funlock(f);
    return done/width;
}
/*@*/
int fputc(int c,FILE *f){unsigned char b=c;return fwrite(&b,1,1,f)==1?b:-1;}
/*@*/
int putc(int c,FILE *f){return fputc(c,f);}
/*@*/
int putchar(int c){return fputc(c,&__out);}
/*@*/
int fgetc(FILE *f){unsigned char c;return fread(&c,1,1,f)==1?c:-1;}
/*@*/
int getc(FILE *f){return fgetc(f);}
/*@*/
int getchar(void){return fgetc(&__in);}
/*@*/
int __rcc_unlocked_ungetc(int c,FILE *f){if(f->push||c==-1)return -1;if(!f->orientation)f->orientation=-1;f->push=(unsigned char)c+1;f->eof=0;return (unsigned char)c;}
/*@*/
int ungetc(int c,FILE *f){
    int result;__rcc_flock(f);
    result=__rcc_unlocked_ungetc(c,f);
    __rcc_funlock(f);return result;
}
/*@*/
int fputs(const char *s,FILE *f){size_t n=strlen(s);return fwrite(s,1,n,f)==n?0:-1;}
/*@*/
int __rcc_unlocked_puts(const char *s){if(fputs(s,&__out)<0)return -1;return putchar('\n');}
/*@*/
int puts(const char *s){
    int result;__rcc_flock(&__out);
    result=__rcc_unlocked_puts(s);
    __rcc_funlock(&__out);return result;
}
/*@*/
char *__rcc_unlocked_fgets(char *s,int n,FILE *f){
    int i=0,c;
    while(i+1<n){c=fgetc(f);if(c==-1){if(i==0||f->bad)return 0;break;}s[i++]=c;if(c=='\n')break;}
    s[i]=0;return s;
}
/*@*/
char *fgets(char *s,int n,FILE *f){
    char *result;__rcc_flock(f);
    result=__rcc_unlocked_fgets(s,n,f);
    __rcc_funlock(f);return result;
}
/*@*/
/*@*/
int ferror(FILE *f){
    int bad;__rcc_flock(f);bad=f->bad;__rcc_funlock(f);return bad;
}
/*@*/
int feof(FILE *f){
    int end;__rcc_flock(f);end=f->eof;__rcc_funlock(f);return end;
}
/*@*/
void clearerr(FILE *f){__rcc_flock(f);f->bad=f->eof=0;__rcc_funlock(f);}
/*@*/
int setvbuf(FILE *f,char *buf,int mode,size_t n){
    int own=0;
    if((unsigned)mode>2)return -1;
    if(mode==2){buf=0;n=0;}
    else if(!buf){
        if(!n)n=1024;
        buf=malloc(n);if(!buf)return -1;
        own=1;
    }else if(!n)return -1;
    __rcc_flock(f);
    if(f->owned)free(f->buffer);
    f->owned=own;f->mode=mode;f->buffer=buf;f->capacity=n;
    __rcc_funlock(f);return 0;
}
/*@*/
void setbuf(FILE *f,char *buf){setvbuf(f,buf,buf?0:2,1024);}
/*@*/
FILE *__rcc_attach(int fd,int flags,char *path,int temp){
    FILE *f=calloc(1,sizeof(FILE)+1024);
    if(!f){
        __close(fd);if(temp)__delete(path);free(path);return 0;
    }
    f->fd=fd;f->flags=flags;f->path=path;f->temp=temp;
    __rcc_lock(&__streams_lock);
    f->next=__streams;__streams=f;
    __streams_lock=0;return f;
}
/*@*/
int __rcc_open_file(const char *path,const char *mode,int *flags){
    int fd;
    if(!path||!mode||!*mode)return -1;
    *flags=strchr(mode,'+')?2:(*mode=='r'?0:1);
    if(*mode=='w')*flags|=64|512;
    else if(*mode=='a')*flags|=64|1024;
    else if(*mode!='r')return -1;
    if(*mode=='w'&&strchr(mode,'x'))*flags|=128;
    fd=__open(path,*flags,0666);
    if(fd<0){__rcc_errno=-fd;return -1;}
    if((*flags&1024)&&(*flags&3)==1)__seek(fd,0,2);
    else if(*flags&1024)__seek(fd,0,0);
    return fd;
}
/*@*/
FILE *fopen(const char *path,const char *mode){
    int flags,fd=__rcc_open_file(path,mode,&flags);
    char *name;
    if(fd<0)return 0;
    name=strdup(path);
    if(!name){__close(fd);return 0;}
    return __rcc_attach(fd,flags,name,0);
}
/*@*/
int __rcc_detach(FILE *f){
    int status=__rcc_drain(f);
    if(__close(f->fd)<0)status=-1;
    if(f->temp&&__delete(f->path)<0)status=-1;
    if(f->owned)free(f->buffer);
    free(f->path);
    f->fd=-1;
    f->buffer=f->path=0;
    f->pos=f->end=f->capacity=f->used=0;
    f->owned=f->temp=f->push=f->eof=f->bad=f->mode=f->orientation=f->utf8=0;
    return status;
}
/*@*/
void __rcc_dispose(FILE *f){
    FILE **p;
    if(f!=&__in&&f!=&__out&&f!=&__err){
        p=&__streams;
        while(*p&&*p!=f)p=&(*p)->next;
        if(*p)*p=f->next;
        free(f);
    }
}
/*@*/
int fclose(FILE *f){
    int status;
    __rcc_lock(&__streams_lock);
    __rcc_flock(f);
    status=__rcc_detach(f);
    __rcc_funlock(f);
    __rcc_dispose(f);
    __streams_lock=0;
    return status;
}
/*@*/
void __rcc_close_files(void){
    FILE *p;
    __rcc_lock(&__streams_lock);
    while(__streams){
        p=__streams;
        __rcc_flock(p);__rcc_detach(p);__rcc_funlock(p);
        __rcc_dispose(p);
    }
    __streams_lock=0;
    fflush(&__out);fflush(&__err);fflush(&__in);
}
/*@*/
FILE *freopen(const char *name,const char *mode,FILE *f){
    char *path;
    int temp,flags,fd;
    __rcc_lock(&__streams_lock);
    __rcc_flock(f);
    temp=!name&&f->temp;
    path=name?strdup(name):f->path;
    if(!name){f->path=0;f->temp=0;}
    __rcc_detach(f);
    fd=__rcc_open_file(path,mode,&flags);
    if(fd<0){
        if(temp)__delete(path);
        free(path);__rcc_funlock(f);__rcc_dispose(f);__streams_lock=0;
        return 0;
    }
    f->fd=fd;f->flags=flags;f->temp=temp;f->path=path;
    __rcc_funlock(f);__streams_lock=0;
    return f;
}
/*@*/
int fseek(FILE *f,long pos,int origin){
    long pending,result=-1;
    __rcc_flock(f);
    if(__rcc_drain(f)==0){
        pending=origin==1?__rcc_unread(f):0;
        if(pos>=(-9223372036854775807L-1)+pending)result=__seek(f->fd,pos-pending,origin);
        if(result>=0){f->eof=f->push=0;f->pos=f->end=0;}
        else __rcc_errno=-result;
    }
    __rcc_funlock(f);
    return result<0?-1:0;
}
/*@*/
long ftell(FILE *f){
    long pos;
    __rcc_flock(f);
    pos=__seek(f->fd,0,f->used&&(f->flags&1024)?2:1);
    if(pos<0){__rcc_errno=-pos;pos=-1;}
    else if(f->used>9223372036854775807L-pos){__rcc_errno=75;pos=-1;}
    else pos=pos+(long)f->used-__rcc_unread(f);
    __rcc_funlock(f);
    return pos;
}
/*@*/
int fgetpos(FILE *f,fpos_t *p){*p=ftell(f);return *p<0?-1:0;}
/*@*/
int fsetpos(FILE *f,const fpos_t *p){return fseek(f,*p,0);}
/*@*/
void __rcc_unlocked_rewind(FILE *f){fseek(f,0,0);clearerr(f);}
/*@*/
void rewind(FILE *f){
    __rcc_flock(f);
    __rcc_unlocked_rewind(f);
    __rcc_funlock(f);
}
/*@*/
int remove(const char *p){return __delete(p)<0?-1:0;}
/*@*/
int rename(const char *a,const char *b){return __rename(a,b)<0?-1:0;}
/*@*/
char *tmpnam(char *out){
    unsigned n;char *p,*dir=getenv("TMPDIR");
    if(!dir||!*dir)dir=getenv("TEMP");
    if(!dir||!*dir)dir=getenv("TMP");
    if(!dir||!*dir||strlen(dir)>992){
        int probe=__open("/tmp",0,0);
        dir=probe<0?".":"/tmp";
        if(probe>=0)__close(probe);
    }
    if(!out)out=__tmpname;
    strcpy(out,dir);p=out+strlen(dir);
    if(p[-1]!='/'&&p[-1]!='\\')*p++='/';
    strcpy(p,"rcc-");p+=4;
    for(;;){
        int fd;char *q=p;
        n=++__tmpnum;
        do{*q++='0'+n%10;n/=10;}while(n);*q=0;
        fd=__open(out,0,0);if(fd<0)return out;
        __close(fd);
    }
}
/*@*/
FILE *tmpfile(void){
    char *name=malloc(1024);int fd;
    if(!name)return 0;
    do{tmpnam(name);fd=__open(name,2|64|128,0600);}while(fd==-17);
    if(fd<0){free(name);return 0;}
    return __rcc_attach(fd,2,name,1);
}
/*@*/
void __rcc_unlocked_perror(const char *s){
    int code=__rcc_errno;
    if(s&&*s){fputs(s,&__err);fputs(": ",&__err);}
    fputs(strerror(code),&__err);fputc('\n',&__err);
}
/*@*/
void perror(const char *s){
    __rcc_flock(&__err);
    __rcc_unlocked_perror(s);
    __rcc_funlock(&__err);
}
/*@*/
int __rcc_round_up(int negative,int guard,int sticky,int odd){
    int mode=fegetround();
    if(!guard&&!sticky)return 0;
    if(mode==0)return guard&&(sticky||odd);
    return mode==8192?negative:mode==16384?!negative:0;
}
/*@*/
int __rcc_exponent(char *dst,int c,int e,int min){
    char digits[8];
    int n=0,i=0;
    dst[n++]=c;dst[n++]=e<0?'-':'+';
    if(e<0)e=-e;
    do{digits[i++]='0'+e%10;e/=10;}while(e||i<min);
    while(i)dst[n++]=digits[--i];
    return n;
}
/*@*/
int __rcc_hex_text(char *dst,double v,int upper,int prec,int alt,int neg){
    union {double d;unsigned long u;} bits;
    unsigned long sig,guard,sticky;
    int exp,shift,i,n=0;
    const char *digits=upper?"0123456789ABCDEF":"0123456789abcdef";
    bits.d=v;exp=(int)(bits.u>>52);
    sig=bits.u&0xfffffffffffffUL;
    if(exp){exp-=1023;sig|=0x10000000000000UL;}
    else if(sig)exp=-1022;
    if(prec<0){
        prec=13;
        while(prec&&!(sig&(15UL<<(4*(13-prec)))))prec--;
    }else if(prec<13){
        shift=4*(13-prec);
        guard=1UL<<(shift-1);sticky=sig&(guard-1);
        if(__rcc_round_up(neg,!!(sig&guard),!!sticky,(sig>>shift)&1UL))sig+=1UL<<shift;
    }
    dst[n++]=digits[sig>>52];
    if(prec||alt)dst[n++]='.';
    for(i=1;i<=prec;i++)dst[n++]=i<=13?digits[(sig>>(52-4*i))&15UL]:'0';
    return n+__rcc_exponent(dst+n,upper?'P':'p',exp,1);
}
/*@*/
int __rcc_short_digits(char *digits,double x,int *exponent,int g,int sci,int prec){
    union {double d;unsigned long u;} v;
    int exp,k,q,shift,cut,n,i;
    unsigned long scaled,divisor=1,rem,half,value,low;
    v.d=x;exp=(int)(v.u>>52)-1023;
    if(exp< -1022||fegetround())return 0;
    k=(exp*78913)>>18;
    q=17-k;
    scaled=__rcc_scaled((v.u<<11)|(1UL<<63),q,&low);
    if(low+65536UL<low)return 0;
    shift=62-exp-((q*217706)>>16);
    n=18;
    if((scaled>>shift)>=1000000000000000000UL){k++;n++;}
    cut=g?prec:sci?prec+1:k+prec+1;
    if(cut<1||cut>17)return 0;
    for(i=cut;i<n;i++)divisor*=10;
    if(divisor>>(64-shift))return 0;
    divisor<<=shift;half=divisor>>1;
    value=scaled/divisor;rem=scaled-value*divisor;
    if(rem==half&&!low)return 0;
    if(rem>=half)value++;
    for(i=cut;i>=2;i-=2){
        unsigned long quotient=__rcc_mul_high(value>>2,0x28f5c28f5c28f5c3UL)>>2;
        const char *pair="00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899"+2*(value-quotient*100);
        digits[i-2]=pair[0];digits[i-1]=pair[1];value=quotient;
    }
    if(i){digits[0]='0'+value%10;value/=10;}
    if(value){digits[0]='1';k++;cut=1;}
    *exponent=k;
    return cut;
}
/*@*/
int __rcc_decimal_digits(char *digits,double x,int *exp){
    unsigned mul;
    unsigned long m,c;
    int power,k,n=0,i,j,len=0,p=0;
    unsigned blocks[90];
    if(x==0){digits[0]='0';*exp=0;return 1;}
    m=__rcc_sig(x,&power);
    while(power<0&&!(m&1UL)){m>>=1;power++;}
    while(m){blocks[n++]=m%1000000000UL;m/=1000000000UL;}
    if(power<0)p=power;
    k=power<0?-power:power;
    while(k){
        mul=1;
        for(i=0;i<(power<0?13:29)&&k;i++,k--)mul*=power<0?5:2;
        c=0;
        for(j=0;j<n;j++){
            c+=(unsigned long)blocks[j]*mul;
            blocks[j]=c%1000000000UL;
            c/=1000000000UL;
        }
        while(c){blocks[n++]=c%1000000000UL;c/=1000000000UL;}
    }
    for(i=n-1;i>=0;i--){
        mul=100000000;
        while(mul){
            j=blocks[i]/mul;blocks[i]%=mul;mul/=10;
            if(j||len)digits[len++]='0'+j;
        }
    }
    *exp=len+p-1;
    return len;
}
/*@*/
int __float_text(char *dst,double v,int fmt,int precision,int alt,int neg){
    if((fmt=='a'||fmt=='A')&&v<__rcc_inf)return __rcc_hex_text(dst,v,fmt=='A',precision,alt,neg);
    return __rcc_decimal_text(dst,v,fmt,precision,alt,neg);
}
/*@*/
int __rcc_decimal_text(char *dst,double v,int fmt,int precision,int alt,int neg){
    int e,i,n=0,len,cut,odd,sticky,guard,g=fmt=='g'||fmt=='G',sci=fmt=='e'||fmt=='E';
    int upper=fmt>='A'&&fmt<='Z';
    char digits[800];
    if(v!=v){strcpy(dst,upper?"NAN":"nan");return 3;}
    if(v==__rcc_inf){strcpy(dst,upper?"INF":"inf");return 3;}
    if(precision<0)precision=6;
    if(g&&!precision)precision=1;
    len=__rcc_short_digits(digits,v,&e,g,sci,precision);
    if(!len)len=__rcc_decimal_digits(digits,v,&e);
    cut=g?precision:sci?precision+1:e+precision+1;
    if(cut<len){
        odd=cut>0&&((digits[cut-1]-'0')&1);
        guard=cut>=0&&digits[cut]>='5';
        sticky=cut<0||digits[cut]!='5'&&digits[cut]!='0';
        for(i=cut+1;i<len&&!sticky;i++)sticky=digits[i]!='0';
        if(__rcc_round_up(neg,guard,sticky,odd)){
            if(cut<1){e=e+1-cut;len=1;digits[0]='1';}
            else{
                i=cut-1;
                while(i>=0&&digits[i]=='9')digits[i--]='0';
                if(i<0){digits[0]='1';e++;len=1;}
                else{digits[i]++;len=cut;}
            }
        }else if(cut<1){e=0;digits[0]='0';len=1;}
        else len=cut;
    }
    if(g){
        sci=e< -4||e>=precision;
        precision-=sci?1:e+1;
    }
    if(sci&&precision<len){
        dst[n++]=digits[0];
        if(precision){dst[n++]='.';memcpy(dst+n,digits+1,precision);n+=precision;}
    }else for(i=sci?0:(e>0?e:0);i>=-precision;i--){
        int j=sci?-i:e-i;
        if(i==-1)dst[n++]='.';
        dst[n++]=j>=0&&j<len?digits[j]:'0';
    }
    if(!precision&&alt)dst[n++]='.';
    if(g&&!alt&&precision>0){while(n&&dst[n-1]=='0')n--;if(n&&dst[n-1]=='.')n--;}
    if(sci)n+=__rcc_exponent(dst+n,upper?'E':'e',e,2);
    return n;
}
/*@*/
int __rcc_write_span(FILE *f,char *dest,size_t cap,int n,const char *s,int len){
    if(n<0||len<0||len>2147483647-n)return -1;
    if(f){if(__rcc_output(f,s,len)!=len)return -1;}
    else if(n<cap)memcpy(dest+n,s,len<cap-n?len:cap-n);
    return n+len;
}
/*@*/
int __rcc_pad(FILE *f,char *dest,size_t cap,int n,int c,int count){
    char buf[128];int k;
    if(n<0||count<0||count>2147483647-n)return -1;
    if(!f){if(n<cap)memset(dest+n,c,count<cap-n?count:cap-n);return n+count;}
    memset(buf,c,sizeof buf);
    while(count){
        k=count>128?128:count;
        if(__rcc_output(f,buf,k)!=k)return -1;
        n+=k;count-=k;
    }
    return n;
}
/*@*/
int __rcc_unlocked_format(FILE *stream,char *dest,const char *fmt,va_list ap,size_t cap){
    int n=0,i,width,prec,base,len,left,zero,sign,space,alt,wide,negative,extra,zeros;
    int tail,split;
    char buf[1450],prefix[4],c,*s,*digits;
    const wchar_t *ws;
    unsigned long u;long v;double real;
    while(*fmt){
        if(*fmt!='%'){
            len=0;while(fmt[len]&&fmt[len]!='%')len++;
            n=__rcc_write_span(stream,dest,cap,n,fmt,len);
            if(n<0)return -1;
            fmt+=len;continue;
        }
        fmt++;left=zero=sign=space=alt=0;
        while(*fmt&&strchr("-+ 0#",*fmt)){
            if(*fmt=='-')left=1;if(*fmt=='0')zero=1;if(*fmt=='+')sign=1;
            if(*fmt==' ')space=1;if(*fmt=='#')alt=1;fmt++;
        }
        width=0;prec=-1;
        if(*fmt=='*'){width=*(int *)ap;ap-=8;fmt++;if(width==(-2147483647-1))return -1;if(width<0){left=1;width=-width;}}
        else while(isdigit(*fmt)){
            if(width>(2147483647-(*fmt-'0'))/10)return -1;
            width=width*10+*fmt++-'0';
        }
        if(*fmt=='.'){
            fmt++;prec=0;
            if(*fmt=='*'){prec=*(int *)ap;ap-=8;fmt++;}
            else while(isdigit(*fmt)){
                if(prec>(2147483647-(*fmt-'0'))/10)return -1;
                prec=prec*10+*fmt++-'0';
            }
        }
        wide=0;ws=0;
        if(*fmt=='w'){fmt++;wide=__rcc_width(&fmt);if(wide==-3)return -1;}
        else if(*fmt&&strchr("lLjzt",*fmt)){wide=1;if(*fmt=='l'&&fmt[1]=='l')fmt++;fmt++;}
        else if(*fmt=='h'){wide=-1;fmt++;if(*fmt=='h'){wide=-2;fmt++;}}
        c=*fmt++;len=extra=zeros=negative=tail=0;s=buf;
        if(c=='%'){buf[0]='%';len=1;}
        else if(c=='c'){
            if(wide==1){len=wctomb(buf,*(int *)ap);if(len<0)return -1;}
            else{buf[0]=*(int *)ap;len=1;}
            ap-=8;
        }
        else if(c=='s'){
            if(wide==1){
                ws=*(const wchar_t **)ap;ap-=8;
                for(i=0;(prec<0||len<prec)&&ws[i];i++){
                    int k=wctomb(buf,ws[i]);
                    if(k<0||k>2147483647-len)return -1;
                    if(prec>=0&&k>prec-len)break;
                    len+=k;
                }
            }
            else{s=*(char **)ap;ap-=8;if(!s)s="(null)";while((prec<0||len<prec)&&s[len])len++;}
        }else if(c=='n'){
            if(wide==1)**(long **)ap=n;else if(wide==-2)**(signed char **)ap=n;else if(wide<0)**(short **)ap=n;else **(int **)ap=n;
            ap-=8;continue;
        }else if(c&&strchr("aAfFeEgG",c)){
            real=*(double *)ap;ap-=8;negative=__rcc_signbit(real);
            real=fabs(real);
            if(negative||sign||space)prefix[extra++]=negative?'-':sign?'+':' ';
            if(real!=real||real==__rcc_inf)zero=0;
            else{
                if(c=='a'||c=='A'){prefix[extra++]='0';prefix[extra++]=c=='A'?'X':'x';}
                if(prec>1100){
                    if(alt||(c!='g'&&c!='G'))tail=prec-1100;
                    prec=1100;
                }
            }
            len=__float_text(buf,real,c,prec,alt,negative);
        }else if(c&&strchr("diubBxXop",c)){
            base=c=='b'||c=='B'?2:c=='o'?8:c=='x'||c=='X'||c=='p'?16:10;
            digits=c=='X'?"0123456789ABCDEF":"0123456789abcdef";
            if(c=='d'||c=='i'){
                v=wide==1?*(long *)ap:wide==-2?*(signed char *)ap:wide<0?*(short *)ap:*(int *)ap;
                negative=v<0;u=negative?0UL-(unsigned long)v:(unsigned long)v;
                if(negative||sign||space)prefix[extra++]=negative?'-':sign?'+':' ';
            }else u=wide==1||c=='p'?*(unsigned long *)ap:wide==-2?*(unsigned char *)ap:wide<0?*(unsigned short *)ap:*(unsigned *)ap;
            ap-=8;
            if(alt&&base==2&&u){prefix[extra++]='0';prefix[extra++]=c;}
            if(c=='p'||(alt&&base==16&&u)){prefix[extra++]='0';prefix[extra++]=c=='X'?'X':'x';}
            s=buf+sizeof buf;
            if(u||prec!=0)do{*--s=digits[u%base];len++;u/=base;}while(u);
            if(alt&&base==8&&(!len||*s!='0')&&prec<=len)prec=len+1;
            if(prec>=0){zero=0;if(prec>len)zeros=prec-len;}
        }else return -1;
        if((long)n+len+extra+zeros+tail>2147483647L||width>2147483647-n)return -1;
        width-=len+extra+zeros+tail;
        if(width<0)width=0;
        if(!left&&!zero&&width)n=__rcc_pad(stream,dest,cap,n,' ',width);
        if(extra)n=__rcc_write_span(stream,dest,cap,n,prefix,extra);
        if(!left&&zero)zeros+=width;
        if(zeros)n=__rcc_pad(stream,dest,cap,n,'0',zeros);
        if(n<0)return -1;
        if(ws){
            for(i=0;len>0;i++){
                int k=wctomb(buf,ws[i]);
                if(k<0)return -1;
                n=__rcc_write_span(stream,dest,cap,n,buf,k);
                if(n<0)return -1;
                len-=k;
            }
        }else if(tail){
            split=len;
            while(split>0&&s[split-1]!='+'&&s[split-1]!='-')split--;
            if(split>1)split-=2;else split=len;
            n=__rcc_write_span(stream,dest,cap,n,s,split);
            n=__rcc_pad(stream,dest,cap,n,'0',tail);
            if(split<len)n=__rcc_write_span(stream,dest,cap,n,s+split,len-split);
        }else n=__rcc_write_span(stream,dest,cap,n,s,len);
        if(left&&width)n=__rcc_pad(stream,dest,cap,n,' ',width);
        if(n<0)return -1;
    }
    if(!stream&&cap)dest[n<cap?n:cap-1]=0;
    return n;
}
/*@*/
int __format(FILE *stream,char *dest,const char *fmt,va_list ap,size_t cap){
    int result;__rcc_flock(stream);
    result=__rcc_unlocked_format(stream,dest,fmt,ap,cap);
    __rcc_funlock(stream);return result;
}
/*@*/
int __rcc_console_flush(void){
    size_t n=__out.used;
    __out.used=0;
    return __rcc_send(&__out,__output_buffer,n)==n?0:-1;
}
/*@*/
void __rcc_console_finish(void){__rcc_console_flush();}
/*@*/
size_t __rcc_console_output(FILE *f,const char *s,size_t len){
    unsigned long scratch[16];
    size_t at=0,used=f->used;
    if(!f->capacity){
        f->mode=__rcc_terminal(1,scratch)==0;
        f->capacity=1024;
    }
    while(at<len){
        char c=s[at];
        __output_buffer[used++]=c;
        if(used==1024||(c=='\n'&&f->mode)){
            if(__rcc_send(f,__output_buffer,used)!=used){f->used=0;return at;}
            used=0;
        }
        at++;
    }
    f->used=used;
    return len;
}
/*@*/
int __rcc_literal_printf(const char *fmt,...){
    va_list args=__rcc_va();
    char buf[72],*s,c,*digits;
    int wide,base,k,n=0;
    unsigned long u;
    long v;
    __rcc_flock(&__out);
    while(*fmt){
        if(*fmt!='%'){
            s=(char *)fmt;while(*fmt&&*fmt!='%')fmt++;
            k=fmt-s;
        }else{
            fmt++;wide=*fmt=='l';
            if(wide){fmt++;if(*fmt=='l')fmt++;}
            c=*fmt++;
            if(c=='%'){s=buf;*s='%';k=1;}
            else{
                if(c=='s'){s=*(char **)args;k=strlen(s);}
                else if(c=='c'){s=buf;*s=*(int *)args;k=1;}
                else{
                    v=0;
                    if(c=='d'||c=='i'){
                        v=wide?*(long *)args:*(int *)args;
                        u=v<0?0UL-(unsigned long)v:(unsigned long)v;
                    }else u=wide?*(unsigned long *)args:*(unsigned *)args;
                    base=c=='b'||c=='B'?2:c=='o'?8:c=='x'||c=='X'?16:10;
                    digits=c=='X'?"0123456789ABCDEF":"0123456789abcdef";
                    s=buf+72;
                    do{*--s=digits[u%base];u/=base;}while(u);
                    if(v<0)*--s='-';
                    k=buf+72-s;
                }
                args-=8;
            }
        }
        if(__rcc_output(&__out,s,k)!=k){n=-1;break;}
        n+=k;
    }
    __rcc_funlock(&__out);
    return n;
}
/*@*/
int printf(const char *fmt,...){return __format(&__out,0,fmt,__rcc_va(),~0UL);}
/*@*/
int sprintf(char *s,const char *fmt,...){return __format(0,s,fmt,__rcc_va(),~0UL);}
/*@*/
int fprintf(FILE *f,const char *fmt,...){return __format(f,0,fmt,__rcc_va(),~0UL);}
/*@*/
int vprintf(const char *fmt,va_list ap){return __format(&__out,0,fmt,ap,~0UL);}
/*@*/
int vsprintf(char *s,const char *fmt,va_list ap){return __format(0,s,fmt,ap,~0UL);}
/*@*/
int vfprintf(FILE *f,const char *fmt,va_list ap){return __format(f,0,fmt,ap,~0UL);}
/*@*/
int __rcc_scan_number(const char *s,int len,int ch,int base,int real){
    int hex,i,point=0,exponent=0;
    const char *inf="infinity";
    if(!len&&(ch=='+'||ch=='-'))return 1;
    if(len&&(*s=='+'||*s=='-')){s++;len--;}
    if(!len)return isdigit(ch)||(real&&(ch=='.'||tolower(ch)=='n'||tolower(ch)=='i'));
    if(real&&tolower(s[0])=='i')return len<8&&tolower(ch)==inf[len];
    if(real&&tolower(s[0])=='n'){
        if(len<3)return tolower(ch)=="nan"[len];
        if(len==3)return ch=='(';
        return s[len-1]!=')'&&(isalnum(ch)||ch=='_'||ch==')');
    }
    if(len==1&&s[0]=='0'){
        if((real||!base||base==16)&&tolower(ch)=='x')return 1;
        if(!real&&(!base||base==2)&&tolower(ch)=='b')return 1;
    }
    hex=len>=2&&s[0]=='0'&&tolower(s[1])=='x';
    if(!real){
        if(!base)base=hex?16:s[0]!='0'?10:len>=2&&tolower(s[1])=='b'?2:8;
        if(base==16)return isxdigit(ch);
        return ch>='0'&&ch<'0'+base;
    }
    for(i=hex?2:0;i<len;i++){
        if(s[i]=='.')point=1;
        if(tolower(s[i])==(hex?'p':'e'))exponent=i;
    }
    if(exponent)return isdigit(ch)||(exponent==len-1&&(ch=='-'||ch=='+'));
    if(ch=='.')return !point;
    return (hex?isxdigit(ch):isdigit(ch))||tolower(ch)==(hex?'p':'e');
}
/*@*/
int __rcc_scan_ch(FILE *file,const char **s,const wchar_t **ws,int wide){
    if(file)return wide?(int)fgetwc(file):fgetc(file);
    if(wide)return **ws?*(*ws)++:-1;
    return **s?(unsigned char)*(*s)++:-1;
}
/*@*/
int __rcc_scan_set(const char *s,const char *end,const wchar_t *wide,int ch){
    const char *start=s;
    int first,last;
    while(s<end){
        first=wide?wide[s-start]:(unsigned char)*s;
        if(first==ch)return 1;
        s++;
        if(end-s>=2&&*s=='-'){
            s++;
            last=wide?wide[s-start]:(unsigned char)*s;
            if(first<=ch&&ch<=last)return 1;
            s++;
        }
    }
    return 0;
}
/*@*/
int __rcc_unlocked_scan(FILE *file,const char *str,const char *fmt,va_list ap,const wchar_t *wstr,const wchar_t *wfmt){
    int ch,n=0,count=0,suppress,wide,width,i,base,c,negate=0,ok;
    const char *start=fmt,*set=0;
    const wchar_t *wset=0;
    size_t bytes,units;mbstate_t st;wchar_t wc;char b;
    char buf[1200],*end,*dst;void *out=0;long v;double r;
    ch=__rcc_scan_ch(file,&str,&wstr,wfmt!=0);
    while(*fmt){
        if(isspace(*fmt)){
            fmt++;while(ch>=0&&(wfmt?iswspace(ch):isspace(ch))){ch=__rcc_scan_ch(file,&str,&wstr,wfmt!=0);n++;}
            continue;
        }
        if(*fmt!='%'||fmt[1]=='%'){
            if(*fmt=='%')fmt++;
            if((wfmt?wfmt[fmt-start]:(unsigned char)*fmt)!=ch)break;
            fmt++;
            ch=__rcc_scan_ch(file,&str,&wstr,wfmt!=0);n++;continue;
        }
        fmt++;suppress=*fmt=='*';if(suppress)fmt++;
        width=0;while(isdigit(*fmt))width=width*10+*fmt++-'0';
        wide=0;
        if(*fmt=='w'){fmt++;wide=__rcc_width(&fmt);if(wide==-3)break;}
        else if(*fmt=='h'){wide=-1;fmt++;if(*fmt=='h'){wide=-2;fmt++;}}
        else if(*fmt&&strchr("lLjzt",*fmt)){wide=1;if(*fmt=='l'&&fmt[1]=='l')fmt++;fmt++;}
        c=*fmt++;
        if(!suppress){out=*(void **)ap;ap-=8;}
        if(c=='n'){
            if(!suppress){if(wide==1)*(long *)out=n;else if(wide==-2)*(signed char *)out=n;else if(wide<0)*(short *)out=n;else *(int *)out=n;}
            continue;
        }
        if(c!='c'&&c!='[')while(ch>=0&&(wfmt?iswspace(ch):isspace(ch))){ch=__rcc_scan_ch(file,&str,&wstr,wfmt!=0);n++;}
        if(ch<0){if(!count)return -1;break;}
        if(c=='['){
            negate=*fmt=='^';if(negate)fmt++;
            set=fmt;
            if(wfmt)wset=wfmt+(fmt-start);
            do{if(!*fmt)return count;fmt++;}while(*fmt!=']');
            fmt++;
        }
        if(c=='c'||c=='s'||c=='['){
            if(!width)width=c=='c'?1:2147483647;
            dst=out;i=0;bytes=0;st=0;
            while(ch>=0&&i<width){
                if(c=='s'&&(wfmt?iswspace(ch):isspace(ch)))break;
                if(c=='['&&__rcc_scan_set(set,fmt-1,wset,ch)==negate)break;
                wc=ch;
                if(wide==1&&!wfmt){
                    for(;;){
                        b=ch;units=__rcc_decode(&wc,&b,1,&st,__rcc_utf8);
                        if(units!=(size_t)-2)break;
                        n++;ch=__rcc_scan_ch(file,&str,&wstr,0);
                        if(ch<0){__rcc_errno=84;return count?count:-1;}
                    }
                    if(units==(size_t)-1)return count?count:-1;
                }
                if(!suppress){
                    if(wide==1)((wchar_t *)out)[i]=wc;
                    else if(wfmt){
                        units=__rcc_encode(dst+bytes,wc,__rcc_utf8);
                        if(units==(size_t)-1)return count?count:-1;
                        bytes+=units;
                    }else dst[bytes++]=ch;
                }
                i++;n++;ch=__rcc_scan_ch(file,&str,&wstr,wfmt!=0);
            }
            if(c=='c'&&i<width)return count?count:-1;
            if(!i)break;
            if(!suppress&&c!='c'){if(wide==1)((wchar_t *)out)[i]=0;else dst[bytes]=0;}
        }else{
            if(!width||width>1199)width=1199;
            base=c=='b'||c=='B'?2:c=='o'?8:c=='x'||c=='X'||c=='p'?16:c=='i'?0:10;
            i=0;
            while(i<width&&ch>=0){
                ok=__rcc_scan_number(buf,i,ch,base,!!strchr("aAfFeEgG",c));
                if(!ok)break;
                buf[i++]=ch;ch=__rcc_scan_ch(file,&str,&wstr,wfmt!=0);
            }
            buf[i]=0;if(!i)break;
            if(c&&strchr("aAfFeEgG",c)){
                r=__rcc_read_float(buf,&end,!wide);if(end!=buf+i)break;
                if(!suppress){if(wide)*(double *)out=r;else *(float *)out=r;}
            }else{
                if(c=='i'||c=='d')v=strtol(buf,&end,base);else v=strtoul(buf,&end,base);
                if(end!=buf+i)break;
                if(!suppress){if(wide==1||c=='p')*(long *)out=v;else if(wide==-2)*(signed char *)out=v;else if(wide<0)*(short *)out=v;else *(int *)out=v;}
            }
            n+=end-buf;
        }
        if(!suppress)count++;
    }
    if(file&&ch>=0){if(wfmt)ungetwc(ch,file);else ungetc(ch,file);}
    return !count&&ch<0&&*fmt?-1:count;
}
/*@*/
int __scan(FILE *file,const char *str,const char *fmt,va_list ap,const wchar_t *wstr,const wchar_t *wfmt){
    int result;__rcc_flock(file);
    result=__rcc_unlocked_scan(file,str,fmt,ap,wstr,wfmt);
    __rcc_funlock(file);return result;
}
/*@*/
int scanf(const char *fmt,...){return __scan(&__in,0,fmt,__rcc_va(),0,0);}
/*@*/
int sscanf(const char *s,const char *fmt,...){return __scan(0,s,fmt,__rcc_va(),0,0);}
/*@*/
int fscanf(FILE *f,const char *fmt,...){return __scan(f,0,fmt,__rcc_va(),0,0);}
/*@*/
double fabs(double x){union {double v;unsigned long u;} a;a.v=x;a.u&=0x7fffffffffffffffUL;return a.v;}
/*@*/
double modf(double v,double *whole){
    if(v!=v){*whole=v;return v;}
    if(fabs(v)>=0x1p52){*whole=v;return copysign(0.0,v);}
    *whole=copysign((double)(long)v,v);
    return copysign(v-*whole,v);
}
/*@*/
double ceil(double x){double i,r=modf(x,&i);return r>0?i+1:i;}
/*@*/
double floor(double x){double i,r=modf(x,&i);return r<0?i-1:i;}
/*@*/
double fmod(double x,double y){int q;return __rcc_remquo(x,y,&q,0);}
/*@*/
double frexp(double v,int *exp){
    union {double d;unsigned long bits;} u;
    int e,shift=0;
    u.d=v;e=(u.bits>>52)&2047;
    if(!v||e==2047){*exp=0;return v;}
    if(!e){u.d=v*0x1p54;shift=54;e=(u.bits>>52)&2047;}
    *exp=e-1022-shift;
    u.bits=(u.bits&0x800fffffffffffffUL)|0x3fe0000000000000UL;
    return u.d;
}
/*@*/
double ldexp(double v,int e){
    union {double d;unsigned long bits;} u;
    int a;
    u.d=v;a=(u.bits>>52)&2047;
    if(!v||!e||a==2047)return v;
    if(!a){u.d=v*0x1p54;a=((u.bits>>52)&2047)-54;}
    a+=e>2200?2200:e< -2200?-2200:e;
    if(a>=2047){__rcc_errno=34;return copysign(0x1p1023,v)*0x1p1023;}
    if(a< -53){__rcc_errno=34;return copysign(0x1p-1022,v)*0x1p-1022;}
    u.bits=(u.bits&0x800fffffffffffffUL)|((unsigned long)(a<=0?a+54:a)<<52);
    if(a>0)return u.d;
    v=u.d*0x1p-54;
    if(!v)__rcc_errno=34;
    return v;
}
/*@*/
double sqrt(double x){
    if(x<0)__rcc_errno=33;
    return __rcc_sqrt(x);
}
/*@*/
double exp(double x){
    int n,i;double a,r=1;
    if(x>709.782712893384){__rcc_errno=34;return __rcc_inf;}if(x< -745.14){__rcc_errno=34;return 0;}
    n=(int)(x*1.4426950408889634+(x>=0?0.5:-0.5));
    a=(x-n*0.6931471803691238)-n*1.9082149292705877e-10;
    for(i=18;i>0;i--)r=1+a*r/i;return ldexp(r,n);
}
/*@*/
double log(double x){
    int n,i;double z,t,r,a;
    if(x<=0){__rcc_errno=x==0?34:33;return x==0?-__rcc_inf:__rcc_nan;}if(x==__rcc_inf)return x;
    a=frexp(x,&n);if(a<0.7071067811865476){a*=2;n--;}
    z=(a-1)/(a+1);t=z;r=z;
    for(i=3;i<=29;i+=2){t*=z*z;r+=t/i;}
    return 2*r+n*0.6931471805599453;
}
/*@*/
double log10(double v){return log(v)*0.4342944819032518;}
/*@*/
double pow(double x,double y){
    double r=1;long n;
    if(!y)return 1;
    if(!x){if(y<0){__rcc_errno=34;return __rcc_inf;}return 0;}
    if(fabs(y)<2147483648.0&&y==(long)y){
        n=(long)fabs(y);while(n){if(n&1)r*=x;x*=x;n>>=1;}return y<0?1/r:r;
    }
    if(x<0){__rcc_errno=33;return 0;}return exp(y*log(x));
}
/*@*/
double __rcc_reduce(double x,int *quadrant){
    const unsigned long *inv=__rcc_two_over_pi;
    unsigned long m,p[22],w[4],carry=0,t;
    int i,e,pos,shift,up;
    double f;
    if(x<=0x1.921fb54442d18p-1){*quadrant=0;return x;}
    if(x<0x1p18){
        i=(int)(x*0x1.45f306dc9c883p-1+0.5);
        *quadrant=i&3;
        return ((x-i*0xc90fdaa2p-31)-i*0x85a308d3p-65)-i*0x13198a2e037073p-121;
    }
    m=__rcc_sig(x,&e);
    for(i=0;i<20;i++){
        t=m*inv[i];p[i]=t+carry;
        carry=__rcc_mul_high(m,inv[i])+(p[i]<t);
    }
    p[20]=carry;p[21]=0;
    pos=(1280-e)/64;shift=(1280-e)%64;
    for(i=0;i<4;i++){
        w[i]=p[pos-i]>>shift;
        if(shift)w[i]|=p[pos-i+1]<<(64-shift);
    }
    up=w[1]>>63;
    *quadrant=(w[0]+up)&3;
    if(up){w[1]=~w[1];w[2]=~w[2];w[3]=~w[3];}
    f=(double)w[1]*0x1p-64+((double)w[2]*0x1p-128+(double)w[3]*0x1p-192);
    return (up?-f:f)*0x1.921fb54442d18p0;
}
/*@*/
double __rcc_trig(double x,int mode){
    int q;
    double t=fabs(x),z,s,c;
    if(!x)return mode==1?1.0:x;
    if(x!=x)return x+x;
    if(t==__rcc_inf){__rcc_errno=33;return x-x;}
    t=__rcc_reduce(t,&q);
    if(x<0){q=-q;t=-t;}
    if(mode==1)q++;
    z=t*t;
    if(!(q&1)||mode==2){
        s=t+t*z*(-1.66666666666666657e-1
            +z*(8.33333333333333322e-3
            +z*(-1.98412698412698413e-4
            +z*(2.75573192239858925e-6
            +z*(-2.50521083854417202e-8
            +z*(1.60590438368216133e-10
            +z*(-7.64716373181981641e-13
            +z*(2.81145725434552060e-15
            +z*(-8.22063524662432950e-18)))))))));
        if(mode!=2)return q&2?-s:s;
    }
    c=1.0+z*(-5.00000000000000000e-1
        +z*(4.16666666666666644e-2
        +z*(-1.38888888888888894e-3
        +z*(2.48015873015873016e-5
        +z*(-2.75573192239858883e-7
        +z*(2.08767569878681002e-9
        +z*(-1.14707455977297245e-11
        +z*(4.77947733238738525e-14
        +z*(-1.56192069685862253e-16
        +z*(4.11031762331216484e-19))))))))));
    if(mode==2)return q&1?-c/s:s/c;
    return q&2?-c:c;
}
/*@*/
double sin(double x){return __rcc_trig(x,0);}
/*@*/
double cos(double x){return __rcc_trig(x,1);}
/*@*/
double tan(double x){return __rcc_trig(x,2);}
/*@*/
double atan(double x){
    int i,neg=x<0,recip,shift;double v,t,r;
    if(!x)return x;
    v=fabs(x);recip=v>1;if(recip)v=1/v;
    shift=v>0.414213562373095;if(shift)v=(v-1)/(v+1);
    t=r=v;for(i=3;i<=49;i+=2){t*= -v*v;r+=t/i;}
    if(shift)r+=0.7853981633974483;
    if(recip)r=1.5707963267948966-r;
    return neg?-r:r;
}
/*@*/
double atan2(double y,double x){
    double pi=3.141592653589793;
    if(x!=x||y!=y)return x+y;
    if(!y)return copysign(__rcc_signbit(x)?pi:0.0,y);
    if(!x)return copysign(pi*0.5,y);
    if(fabs(y)==__rcc_inf){
        if(fabs(x)==__rcc_inf)return copysign(x<0?pi*0.75:pi*0.25,y);
        return copysign(pi*0.5,y);
    }
    if(x>0)return atan(y/x);
    return atan(y/x)+copysign(pi,y);
}
/*@*/
double asin(double x){if(fabs(x)>1){__rcc_errno=33;return 0;}return atan2(x,sqrt((1-x)*(1+x)));}
/*@*/
double acos(double x){if(fabs(x)>1){__rcc_errno=33;return 0;}return atan2(sqrt((1-x)*(1+x)),x);}
/*@*/
double cosh(double x){return 0.5*(exp(x)+exp(-x));}
/*@*/
double sinh(double x){if(fabs(x)<1e-7)return x;return 0.5*(exp(x)-exp(-x));}
/*@*/
double tanh(double x){if(x>20)return 1;if(x< -20)return -1;return sinh(x)/cosh(x);}
/*@*/
time_t time(time_t *out){time_t v=__time();if(out)*out=v;return v;}
/*@*/
clock_t clock(void){return __clock();}
/*@*/
double difftime(time_t a,time_t b){return (double)a-(double)b;}
/*@*/
long __floor_div(long a,long b){return a/b-(a%b<0);}
/*@*/
long __yearstart(long year){
    long y=year-1;
    return 365*y+__floor_div(y,4)-__floor_div(y,100)+__floor_div(y,400)-719162;
}
/*@*/
int __monthlen(long y,int m){
    if(m==1)return 28+(y%4==0&&(y%100!=0||y%400==0));
    return 30+((m+(m>=7)+1)%2);
}
/*@*/
struct tm *gmtime_r(const time_t *t,struct tm *p){
    long d=__floor_div(*t,86400),s=(*t%86400+86400)%86400;
    long y=1970+__floor_div(d*400,146097);
    int m=0;
    if(y< -2147481748L||y>2147485547L)return 0;
    while(__yearstart(y)>d)y--;
    while(__yearstart(y+1)<=d)y++;
    p->tm_hour=s/3600;p->tm_min=s/60%60;p->tm_sec=s%60;
    p->tm_year=y-1900;p->tm_wday=((d+4)%7+7)%7;
    d-=__yearstart(y);p->tm_yday=d;
    while(d>=__monthlen(y,m)){d-=__monthlen(y,m);m++;}
    p->tm_mon=m;p->tm_mday=d+1;p->tm_isdst=0;return p;
}
/*@*/
struct tm *gmtime(const time_t *t){return gmtime_r(t,&__calendar);}
/*@*/
struct tm *localtime_r(const time_t *t,struct tm *p){return gmtime_r(t,p);}
/*@*/
struct tm *localtime(const time_t *t){return gmtime(t);}
/*@*/
time_t mktime(struct tm *p){
    long y=p->tm_year+1900L+__floor_div(p->tm_mon,12);
    long d=__yearstart(y)+p->tm_mday-1;
    int i,m=(p->tm_mon%12+12)%12;
    time_t s;
    struct tm *q;
    for(i=0;i<m;i++)d+=__monthlen(y,i);
    s=d*86400+p->tm_hour*3600L+p->tm_min*60L+p->tm_sec;
    q=localtime_r(&s,p);if(!q)return -1;return s;
}
/*@*/
time_t timegm(struct tm *p){return mktime(p);}
/*@*/
size_t strftime(char *s,size_t cap,const char *fmt,const struct tm *p){
    char *days[]={"Sunday","Monday","Tuesday","Wednesday","Thursday","Friday","Saturday"};
    char *months[]={"January","February","March","April","May","June","July","August","September","October","November","December"};
    char b[80];
    size_t n=0,len;
    int c;
    while((c=*fmt++)!=0){
        if(c!='%'){if(n>=cap)return 0;s[n++]=c;continue;}
        c=*fmt++;
        switch(c){
            case 'a':sprintf(b,"%.3s",days[p->tm_wday]);break;
            case 'A':strcpy(b,days[p->tm_wday]);break;
            case 'b':sprintf(b,"%.3s",months[p->tm_mon]);break;
            case 'B':strcpy(b,months[p->tm_mon]);break;
            case 'c':strftime(b,80,"%a %b %d %X %Y",p);break;
            case 'd':sprintf(b,"%02d",p->tm_mday);break;
            case 'H':sprintf(b,"%02d",p->tm_hour);break;
            case 'I':sprintf(b,"%02d",(p->tm_hour+11)%12+1);break;
            case 'j':sprintf(b,"%03d",p->tm_yday+1);break;
            case 'm':sprintf(b,"%02d",p->tm_mon+1);break;
            case 'M':sprintf(b,"%02d",p->tm_min);break;
            case 'p':strcpy(b,p->tm_hour<12?"AM":"PM");break;
            case 'S':sprintf(b,"%02d",p->tm_sec);break;
            case 'U':sprintf(b,"%02d",(p->tm_yday+7-p->tm_wday)/7);break;
            case 'w':sprintf(b,"%d",p->tm_wday);break;
            case 'W':sprintf(b,"%02d",(p->tm_yday+7-(p->tm_wday+6)%7)/7);break;
            case 'x':strftime(b,80,"%m/%d/%y",p);break;
            case 'X':strftime(b,80,"%H:%M:%S",p);break;
            case 'y':sprintf(b,"%02d",(p->tm_year%100+100)%100);break;
            case 'Y':sprintf(b,"%04ld",p->tm_year+1900L);break;
            case 'Z':strcpy(b,"UTC");break;
            case '%':strcpy(b,"%");break;
            default:return 0;
        }
        len=strlen(b);if(n+len>=cap)return 0;memcpy(s+n,b,len);n+=len;
    }
    if(n>=cap)return 0;s[n]=0;return n;
}
/*@*/
char *asctime(const struct tm *p){
    char a[16],b[16];
    strftime(a,16,"%a %b",p);strftime(b,16,"%X",p);
    sprintf(__datebuf,"%s %2d %s %ld\n",a,p->tm_mday,b,p->tm_year+1900L);return __datebuf;
}
/*@*/
char *ctime(const time_t *t){return asctime(localtime(t));}

/*@*/
int __rcc_real_snprintf(char *s,size_t cap,const char *fmt,...){
    double value=*(double *)__rcc_va();
    int neg=__rcc_signbit(value),prec=-1,n=0;
    char buf[1450],code;
    size_t used;
    fmt++;
    if(*fmt=='.'){
        prec=0;fmt++;
        while((unsigned)(*fmt-'0')<10){prec=10*prec+*fmt-'0';fmt++;}
    }
    code=*fmt;
    if(neg)buf[n++]='-';
    value=fabs(value);
    if((code=='a'||code=='A')&&value<__rcc_inf){
        buf[n++]='0';buf[n++]=code=='a'?'x':'X';
    }
    n+=__float_text(buf+n,value,code,prec,0,neg);
    if(cap){
        used=n<cap?n:cap-1;
        memcpy(s,buf,used);
        s[used]=0;
    }
    return n;
}
/*@*/
int snprintf(char *s,size_t cap,const char *fmt,...){return __format(0,s,fmt,__rcc_va(),cap);}
/*@*/
int vsnprintf(char *s,size_t cap,const char *fmt,va_list ap){return __format(0,s,fmt,ap,cap);}
/*@*/
int isblank(int c){return c==' '||c=='\t';}
/*@*/
long long llabs(long long n){return n<0?-n:n;}
/*@*/
long long atoll(const char *s){return strtol(s,0,10);}
/*@*/
long long strtoll(const char *s,char **end,int base){return strtol(s,end,base);}
/*@*/
unsigned long long strtoull(const char *s,char **end,int base){return strtoul(s,end,base);}
/*@*/
[[noreturn]] void _Exit(int status){__exit(status);}
/*@*/
double trunc(double x){return x<0?ceil(x):floor(x);}
/*@*/
double round(double x){double y=trunc(x);if(x-y>=0.5)return y+1;if(y-x>=0.5)return y-1;return y;}
/*@*/
double fmin(double x,double y){return x<y||y!=y?x:y;}
/*@*/
double fmax(double x,double y){return x>y||y!=y?x:y;}
/*@*/
float sqrtf(float x){return sqrt(x);}
/*@*/
float fabsf(float x){union {float x;unsigned u;} v;v.x=x;v.u&=0x7fffffffU;return v.x;}
/*@*/
float copysignf(float x,float y){return __rcc_signbitf(y)?-fabsf(x):fabsf(x);}
/*@*/
int timespec_get(struct timespec *t,int base){
    return base==1&&t&&__rcc_now(t)==0?base:0;
}
/*@*/
int at_quick_exit(__callback f){return __rcc_register(&__quick,f);}
/*@*/
[[noreturn]] void quick_exit(int status){__rcc_run_actions(&__quick);__exit(status);}
/*@*/
char *strndup(const char *s,size_t n){
    char *p;size_t i=0;while(i<n&&s[i])i++;
    p=malloc(i+1);if(p){memcpy(p,s,i);p[i]=0;}return p;
}
/*@*/
char *strdup(const char *s){return strndup(s,strlen(s));}
/*@*/
void *memccpy(void *dst,const void *src,int c,size_t n){
    unsigned char *p=dst;const unsigned char *q=src;
    while(n--){*p++=*q;if(*q++==(unsigned char)c)return p;}return 0;
}
/*@*/
void *memset_explicit(void *dst,int c,size_t n){return __rcc_bytes_fill(dst,c,n);}
/*@*/
void free_sized(void *ptr,size_t size){free(ptr);}
/*@*/
void free_aligned_sized(void *ptr,size_t alignment,size_t size){free(ptr);}
/*@*/
int timespec_getres(struct timespec *t,int base){
    return base==1&&(!t||__rcc_resolution(t)==0)?base:0;
}
/*@*/
unsigned long __rcc_bits(unsigned long x,int width,int op){
    unsigned long mask=~0UL>>(64-width),v=x&mask;
    unsigned int n=0;
    if(op==1||op==3||op==4||op==6||op==8)v^=mask;
    if(op<8){
        if(!v)return op<4?width:0;
        if(op&2)n=63-__rcc_leading_zeros(v&(0UL-v));
        else n=__rcc_leading_zeros(v)+width-64;
        return n+(op>=4);
    }
    if(op<=9){while(v){n++;v&=v-1;}return n;}
    if(op==10)return v&&!(v&(v-1));
    if(op==13){if(v<=1)return 1;v--;}
    n=64-__rcc_leading_zeros(v);
    if(op==11)return n;
    if(op==12)return n?1UL<<(n-1):0;
    return n<width?1UL<<n:0;
}
/*@*/
_Bool __rcc_checked(void *dst,unsigned long a,unsigned long b,int flags,int width,int op){
    int na=(flags&1)&&(a>>63),nb=(flags&2)&&(b>>63),neg,overflow=0;
    unsigned long x=na?0UL-a:a,y=nb?0UL-b:b,z,max=~0UL>>(64-width),low;
    if(op==2){
        neg=na!=nb;
        overflow=y&&x>~0UL/y;
        z=x*y;
    }else{
        nb^=op;
        if(na==nb){z=x+y;overflow=z<x;neg=na;}
        else if(x>=y){z=x-y;neg=na;}
        else{z=y-x;neg=nb;}
    }
    if(!z)neg=0;
    if(flags&4)overflow|=z>(max>>1)+neg;
    else overflow|=neg||z>max;
    low=(neg?0UL-z:z)&max;
    if(width<=8)*(unsigned char *)dst=low;
    else if(width<=16)*(unsigned short *)dst=low;
    else if(width<=32)*(unsigned *)dst=low;
    else *(unsigned long *)dst=low;
    return overflow;
}
/*@*/
size_t wcslen(const wchar_t *s){size_t i=0;while(s[i])i++;return i;}
/*@*/
wchar_t *wcscpy(wchar_t *d,const wchar_t *s){return wmemcpy(d,s,wcslen(s)+1);}
/*@*/
wchar_t *wcsncpy(wchar_t *d,const wchar_t *s,size_t n){
    size_t i=0;while(i<n&&s[i]){d[i]=s[i];i++;}while(i<n)d[i++]=0;return d;
}
/*@*/
wchar_t *wcscat(wchar_t *d,const wchar_t *s){wcscpy(d+wcslen(d),s);return d;}
/*@*/
wchar_t *wcsncat(wchar_t *d,const wchar_t *s,size_t n){
    wchar_t *p=d+wcslen(d);while(n--&&*s)*p++=*s++;*p=0;return d;
}
/*@*/
int wcscmp(const wchar_t *a,const wchar_t *b){return wcsncmp(a,b,~0UL);}
/*@*/
int wcsncmp(const wchar_t *a,const wchar_t *b,size_t n){
    while(n--){if(*a!=*b)return *a<*b?-1:1;if(!*a)break;a++;b++;}return 0;
}
/*@*/
int wcscoll(const wchar_t *a,const wchar_t *b){return wcscmp(a,b);}
/*@*/
size_t wcsxfrm(wchar_t *d,const wchar_t *s,size_t n){size_t m=wcslen(s);if(n)wmemcpy(d,s,n>m?m+1:n);return m;}
/*@*/
wchar_t *wcschr(const wchar_t *s,wchar_t c){while(*s&&*s!=c)s++;return *s==c?(wchar_t *)s:0;}
/*@*/
wchar_t *wcsrchr(const wchar_t *s,wchar_t c){wchar_t *r=0;do{if(*s==c)r=(wchar_t *)s;}while(*s++);return r;}
/*@*/
size_t wcscspn(const wchar_t *s,const wchar_t *reject){size_t n=0;while(s[n]&&!wcschr(reject,s[n]))n++;return n;}
/*@*/
size_t wcsspn(const wchar_t *s,const wchar_t *accept){size_t n=0;while(s[n]&&wcschr(accept,s[n]))n++;return n;}
/*@*/
wchar_t *wcspbrk(const wchar_t *s,const wchar_t *set){s+=wcscspn(s,set);return *s?(wchar_t *)s:0;}
/*@*/
wchar_t *wcsstr(const wchar_t *s,const wchar_t *t){
    size_t n=wcslen(t);if(!n)return (wchar_t *)s;
    while(*s){if(!wcsncmp(s,t,n))return (wchar_t *)s;s++;}return 0;
}
/*@*/
wchar_t *wcstok(wchar_t *s,const wchar_t *sep,wchar_t **next){
    wchar_t *p;if(!s)s=*next;if(!s)return 0;
    p=s+wcsspn(s,sep);if(!*p){*next=0;return 0;}
    s=p+wcscspn(p,sep);if(*s)*s++=0;*next=s;return p;
}
/*@*/
wchar_t *wmemcpy(wchar_t *d,const wchar_t *s,size_t n){return memcpy(d,s,n*sizeof(wchar_t));}
/*@*/
wchar_t *wmemmove(wchar_t *d,const wchar_t *s,size_t n){return memmove(d,s,n*sizeof(wchar_t));}
/*@*/
wchar_t *wmemset(wchar_t *s,wchar_t c,size_t n){size_t i;for(i=0;i<n;i++)s[i]=c;return s;}
/*@*/
wchar_t *wmemchr(const wchar_t *s,wchar_t c,size_t n){while(n--){if(*s==c)return (wchar_t *)s;s++;}return 0;}
/*@*/
int wmemcmp(const wchar_t *a,const wchar_t *b,size_t n){while(n--){if(*a!=*b)return *a<*b?-1:1;a++;b++;}return 0;}
/*@*/
wint_t btowc(int c){return c>=0&&c<128?c:~0U;}
/*@*/
int wctob(wint_t c){return c<128?(int)c:-1;}
/*@*/
int mbsinit(const mbstate_t *s){return !s||!*s;}
/*@*/
size_t __rcc_ilseq(mbstate_t *st){
    if(st)*st=0;
    __rcc_errno=84;
    return (size_t)-1;
}
/*@*/
size_t __rcc_decode(wchar_t *dst,const char *s,size_t n,mbstate_t *st,int utf8){
    unsigned value=(unsigned)*st&0xffffffU,remaining=*st>>24,b;
    size_t i=0;
    if(!s){s="";n=1;dst=0;}
    if(!n)return (size_t)-2;
    if(!remaining){
        b=(unsigned char)s[i++];
        if(b<128){
            if(dst)*dst=b;
            return b!=0;
        }
        if(!utf8||b<194||b>244)return __rcc_ilseq(st);
        if(b<224){value=b&31;remaining=1;}
        else if(b<240){value=b&15;remaining=2;}
        else{value=b&7;remaining=3;}
    }
    while(remaining){
        if(i==n){*st=(remaining<<24)|value;return (size_t)-2;}
        b=(unsigned char)s[i++];
        if((b&192)!=128||
            (remaining==2&&((value==0&&b<160)||(value==13&&b>=160)))||
            (remaining==3&&((value==0&&b<144)||(value==4&&b>=144))))
            return __rcc_ilseq(st);
        value=(value<<6)|(b&63);
        remaining--;
    }
    if(dst)*dst=value;
    *st=0;
    return i;
}
/*@*/
size_t __rcc_encode(char *s,unsigned c,int utf8){
    int n,i;
    if(!s)return 1;
    if(c<128){*s=c;return 1;}
    if(!utf8||c>0x10ffffU||c-0xd800U<0x800U)return __rcc_ilseq(0);
    n=c<2048?2:c<65536?3:4;
    for(i=n-1;i;i--){s[i]=128|(c&63);c>>=6;}
    s[0]=(n==2?192:n==3?224:240)|c;
    return n;
}
/*@*/
size_t mbrtowc(wchar_t *wc,const char *s,size_t n,mbstate_t *state){
    static thread_local mbstate_t local;
    return __rcc_decode(wc,s,n,state?state:&local,__rcc_utf8);
}
/*@*/
size_t mbrlen(const char *s,size_t n,mbstate_t *state){
    static thread_local mbstate_t local;
    return __rcc_decode(0,s,n,state?state:&local,__rcc_utf8);
}
/*@*/
size_t wcrtomb(char *s,wchar_t c,mbstate_t *state){
    if(state)*state=0;
    return __rcc_encode(s,c,__rcc_utf8);
}
/*@*/
size_t mbsrtowcs(wchar_t *out,const char **src,size_t n,mbstate_t *st){
    static thread_local mbstate_t local;
    size_t i=0,k;
    const char *p=*src;
    mbstate_t copy;
    if(!st)st=&local;
    if(!out){copy=*st;st=&copy;}
    while(!out||i<n){
        k=__rcc_decode(out?out+i:0,p,4,st,__rcc_utf8);
        if(k==(size_t)-1){if(out)*src=p;return k;}
        if(!k){if(out)*src=0;return i;}
        p+=k;i++;
    }
    *src=p;return i;
}
/*@*/
size_t wcsrtombs(char *out,const wchar_t **src,size_t n,mbstate_t *st){
    size_t i=0,j,k;
    const wchar_t *p=*src;char tmp[4];
    while(!out||i<n){
        k=__rcc_encode(tmp,*p,__rcc_utf8);
        if(k==(size_t)-1){if(out)*src=p;return k;}
        if(out){
            if(k>n-i)break;
            for(j=0;j<k;j++)out[i+j]=tmp[j];
            if(st)*st=0;
        }
        if(!*p){if(out)*src=0;return i;}
        p++;i+=k;
    }
    *src=p;return i;
}
/*@*/
wctype_t wctype(const char *name){
    const char *classes[]={"alnum","alpha","blank","cntrl","digit","graph","lower","print","punct","space","upper","xdigit"};
    int i;for(i=0;i<12;i++)if(!strcmp(name,classes[i]))return i+1;return 0;
}
/*@*/
unsigned __rcc_wproperty(wint_t c,unsigned index){
    const unsigned *table=__rcc_wide_table;
    unsigned base=table[0],lo=1,hi=base,mid;
    if(!__rcc_utf8||c>=0x110000U)return 0;
    while(hi-lo>1){
        mid=(lo+hi)>>1;
        if((table[mid]>>11)<=c)lo=mid;
        else hi=mid;
    }
    return table[base+3*(table[lo]&2047)+index];
}
/*@*/
int iswctype(wint_t c,wctype_t t){
    if(!t||t>12)return 0;
    if(c>=128)return (__rcc_wproperty(c,0)>>(t-1))&1;
    switch(t){
        case 1:return isalnum(c);case 2:return isalpha(c);case 3:return isblank(c);
        case 4:return iscntrl(c);case 5:return isdigit(c);case 6:return isgraph(c);
        case 7:return islower(c);case 8:return isprint(c);case 9:return ispunct(c);
        case 10:return isspace(c);case 11:return isupper(c);case 12:return isxdigit(c);
    }return 0;
}
/*@*/
wctrans_t wctrans(const char *s){return !strcmp(s,"tolower")?1:!strcmp(s,"toupper")?2:0;}
/*@*/
wint_t towlower(wint_t c){return c<128?tolower(c):c+__rcc_wproperty(c,1);}
/*@*/
wint_t towupper(wint_t c){return c<128?toupper(c):c+__rcc_wproperty(c,2);}
/*@*/
wint_t towctrans(wint_t c,wctrans_t t){return t==1?towlower(c):t==2?towupper(c):c;}
/*@*/
int iswalnum(wint_t c){return iswctype(c,1);}
/*@*/
int iswalpha(wint_t c){return iswctype(c,2);}
/*@*/
int iswblank(wint_t c){return iswctype(c,3);}
/*@*/
int iswcntrl(wint_t c){return iswctype(c,4);}
/*@*/
int iswdigit(wint_t c){return c<128&&isdigit(c);}
/*@*/
int iswgraph(wint_t c){return iswctype(c,6);}
/*@*/
int iswlower(wint_t c){return iswctype(c,7);}
/*@*/
int iswprint(wint_t c){return iswctype(c,8);}
/*@*/
int iswpunct(wint_t c){return iswctype(c,9);}
/*@*/
int iswspace(wint_t c){
    if(c<128)return isspace(c);
    if(!__rcc_utf8)return 0;
    return c==0x85||c==0xa0||c==0x1680||c-0x2000U<=10||c==0x2028||
        c==0x2029||c==0x202f||c==0x205f||c==0x3000;
}
/*@*/
int iswupper(wint_t c){return iswctype(c,11);}
/*@*/
int iswxdigit(wint_t c){return c<128&&isxdigit(c);}
/*@*/
size_t mbrtoc8(unsigned char *d,const char *s,size_t n,mbstate_t *st){
    static thread_local mbstate_t local;
    wchar_t w;char bytes[4];size_t count,k;
    if(!st)st=&local;
    if(!s)d=0;
    if(*st&&*st<0x1000000UL){
        if(d)*d=*st;
        *st>>=8;
        return (size_t)-3;
    }
    k=__rcc_decode(&w,s,n,st,__rcc_utf8);
    if(k>4)return k;
    count=__rcc_encode(bytes,w,1);
    if(d)*d=bytes[0];
    while(count>1){count--;*st=(*st<<8)|(unsigned char)bytes[count];}
    return k;
}
/*@*/
size_t c8rtomb(char *d,unsigned char c,mbstate_t *st){
    static thread_local mbstate_t local;
    size_t k;wchar_t w;char b;
    if(!st)st=&local;
    b=d?c:0;
    k=__rcc_decode(&w,&b,1,st,1);
    if(k==(size_t)-2)return 0;
    if(k==(size_t)-1)return k;
    return __rcc_encode(d,w,__rcc_utf8);
}
/*@*/
size_t mbrtoc16(unsigned short *d,const char *s,size_t n,mbstate_t *st){
    static thread_local mbstate_t local;
    wchar_t w;size_t k;
    if(!st)st=&local;
    if(!s)d=0;
    if(*st&&*st<0x1000000UL){
        if(d)*d=*st;
        *st=0;
        return (size_t)-3;
    }
    k=__rcc_decode(&w,s,n,st,__rcc_utf8);
    if(k>4)return k;
    if(w>=65536){
        w-=65536;
        *st=0xdc00U|(w&1023);
        w=0xd800U|(w>>10);
    }
    if(d)*d=w;
    return k;
}
/*@*/
size_t c16rtomb(char *d,unsigned short c,mbstate_t *st){
    static thread_local mbstate_t local;
    unsigned w;
    if(!st)st=&local;
    if(!d)c=0;
    if(*st){
        if(c<0xdc00U||c>0xdfffU)return __rcc_ilseq(st);
        w=65536+((*st&1023)<<10)+(c&1023);
        *st=0;
    }else if(c>=0xd800U&&c<=0xdbffU){
        *st=c;return 0;
    }else w=c;
    return __rcc_encode(d,w,__rcc_utf8);
}
/*@*/
size_t mbrtoc32(unsigned int *d,const char *s,size_t n,mbstate_t *st){
    static thread_local mbstate_t local;
    wchar_t w;
    size_t k=__rcc_decode(&w,s,n,st?st:&local,__rcc_utf8);
    if(s&&d&&k<=4)*d=w;
    return k;
}
/*@*/
size_t c32rtomb(char *d,unsigned int c,mbstate_t *st){return wcrtomb(d,c,st);}
/*@*/
int fegetround(void){return __rcc_getfp()&24576;}
/*@*/
int __rcc_rounds(void){
    int mode=fegetround();
    return !mode?1:mode==8192?3:mode==16384?2:0;
}
/*@*/
int fesetround(int mode){if(mode&~24576)return 1;return __rcc_setfp((__rcc_getfp()&~24576)|mode);}
/*@*/
int fetestexcept(int mask){return __rcc_getfp()&mask&61;}
/*@*/
int feclearexcept(int mask){return __rcc_setfp(__rcc_getfp()&~(mask&61));}
/*@*/
int feraiseexcept(int mask){return __rcc_setfp(__rcc_getfp()|(mask&61));}
/*@*/
int fesetexcept(int mask){return feraiseexcept(mask);}
/*@*/
int fegetexceptflag(fexcept_t *p,int mask){*p=fetestexcept(mask);return 0;}
/*@*/
int fetestexceptflag(const fexcept_t *p,int mask){return *p&mask&61;}
/*@*/
int fesetexceptflag(const fexcept_t *p,int mask){feclearexcept(mask);return fesetexcept(*p&mask);}
/*@*/
int fegetenv(fenv_t *p){*p=__rcc_getfp();return 0;}
/*@*/
int fesetenv(const fenv_t *p){return __rcc_setfp(p==(const fenv_t *)-1?8064:*p);}
/*@*/
int feholdexcept(fenv_t *p){fegetenv(p);return feclearexcept(61);}
/*@*/
int feupdateenv(const fenv_t *p){int flags=fetestexcept(61);fesetenv(p);return feraiseexcept(flags);}
/*@*/
int fegetmode(femode_t *p){*p=fegetround();return 0;}
/*@*/
int fesetmode(const femode_t *p){return fesetround(p==(const femode_t *)-1?0:*p);}
/*@*/
int vscanf(const char *fmt,va_list ap){return __scan(&__in,0,fmt,ap,0,0);}
/*@*/
int vsscanf(const char *s,const char *fmt,va_list ap){return __scan(0,s,fmt,ap,0,0);}
/*@*/
int vfscanf(FILE *f,const char *fmt,va_list ap){return __scan(f,0,fmt,ap,0,0);}
/*@*/
long imaxabs(long x){return x<0?-x:x;}
/*@*/
imaxdiv_t imaxdiv(long a,long b){imaxdiv_t r={a/b,a%b};return r;}
/*@*/
lldiv_t lldiv(long long a,long long b){lldiv_t r={a/b,a%b};return r;}
/*@*/
long strtoimax(const char *s,char **end,int base){return strtol(s,end,base);}
/*@*/
unsigned long strtoumax(const char *s,char **end,int base){return strtoul(s,end,base);}
/*@*/
float strtof(const char *s,char **end){return (float)__rcc_read_float(s,end,1);}
/*@*/
long double strtold(const char *s,char **end){return strtod(s,end);}
/*@*/
void *aligned_alloc(size_t alignment,size_t n){
    void *ptr;
    if(!alignment||alignment>(1UL<<30)||(alignment&(alignment-1))){__rcc_errno=22;return 0;}
    if(alignment<16)alignment=16;
    __rcc_lock_heap();ptr=__rcc_allocate(n,alignment);__heap_lock=0;
    return ptr;
}
/*@*/
int __rcc_classify(double x){
    union {double x;unsigned long u;} v;v.x=x;
    unsigned long u=v.u&0x7fffffffffffffffUL;
    if(u<0x10000000000000UL)return u?3:2;
    return u<0x7ff0000000000000UL?4:u==0x7ff0000000000000UL?1:0;
}
/*@*/
int __rcc_classifyf(float x){
    union {float x;unsigned u;} v;v.x=x;
    unsigned u=v.u&0x7fffffffU;
    if(u<0x800000U)return u?3:2;
    return u<0x7f800000U?4:u==0x7f800000U?1:0;
}
/*@*/
int __rcc_signbitf(float x){union {float x;unsigned u;} v;v.x=x;return v.u>>31;}
/*@*/
int __rcc_signbit(double x){union {double x;unsigned long bits;} u;u.x=x;return u.bits>>63;}
/*@*/
int __rcc_lessgreater(double x,double y){return x<y||x>y;}
/*@*/
int __rcc_unordered(double x,double y){return x!=x||y!=y;}
/*@*/
double copysign(double x,double y){return __rcc_signbit(y)?-fabs(x):fabs(x);}
/*@*/
double nextafter(double x,double y){
    union {double v;unsigned long u;} a;
    if(x!=x||y!=y)return x+y;
    if(x==y)return y;
    if(!x)return copysign(0x1p-1074,y);
    a.v=x;if((x<y)==(x>0))a.u++;else a.u--;return a.v;
}
/*@*/
float nextafterf(float x,float y){
    union {float v;unsigned int u;} a;
    if(x!=x||y!=y)return x+y;
    if(x==y)return y;
    if(!x)return copysign(0x1p-149,y);
    a.v=x;if((x<y)==(x>0))a.u++;else a.u--;return a.v;
}
/*@*/
double roundeven(double x){
    double n=trunc(x),d=fabs(x-n);
    if(d>0.5||(d==0.5&&((long)n&1)))return n+copysign(1,x);
    return copysign(n,x);
}
/*@*/
double nearbyint(double x){
    int mode=fegetround();
    return mode==8192?floor(x):mode==16384?ceil(x):mode==24576?trunc(x):roundeven(x);
}
/*@*/
double rint(double x){double r=nearbyint(x);if(r!=x)feraiseexcept(32);return r;}
/*@*/
long lrint(double x){return (long)rint(x);}
/*@*/
long long llrint(double x){return (long long)rint(x);}
/*@*/
long lround(double x){return (long)round(x);}
/*@*/
long long llround(double x){return (long long)round(x);}
/*@*/
double remainder(double x,double y){int q;return remquo(x,y,&q);}
/*@*/
double fdim(double x,double y){return x!=x||y!=y?x+y:x>y?x-y:0.0;}
/*@*/
double fmaximum(double x,double y){return x!=x||y!=y?x+y:x>y||(!x&&!y&&__rcc_signbit(y))?x:y;}
/*@*/
double fminimum(double x,double y){return x!=x||y!=y?x+y:x<y||(!x&&!y&&__rcc_signbit(x))?x:y;}
/*@*/
double fmaximum_num(double x,double y){return x!=x?y:y!=y?x:fmaximum(x,y);}
/*@*/
double fminimum_num(double x,double y){return x!=x?y:y!=y?x:fminimum(x,y);}
/*@*/
double fmaximum_mag(double x,double y){return fabs(x)==fabs(y)?fmaximum(x,y):fabs(x)>fabs(y)||x!=x?x:y;}
/*@*/
double fminimum_mag(double x,double y){return fabs(x)==fabs(y)?fminimum(x,y):fabs(x)<fabs(y)||x!=x?x:y;}
/*@*/
double fmaximum_mag_num(double x,double y){return x!=x?y:y!=y?x:fmaximum_mag(x,y);}
/*@*/
double fminimum_mag_num(double x,double y){return x!=x?y:y!=y?x:fminimum_mag(x,y);}
/*@*/
double exp2(double x){if(x>=-1074&&x<=1023&&x==(int)x)return ldexp(1,(int)x);return exp(x*0.6931471805599453);}
/*@*/
double exp10(double x){return pow(10,x);}
/*@*/
double expm1(double x){double r=1;int i;if(fabs(x)>0.5)return exp(x)-1;for(i=18;i>=2;i--)r=1+x*r/i;return x*r;}
/*@*/
double exp2m1(double x){return expm1(x*0.6931471805599453);}
/*@*/
double exp10m1(double x){return expm1(x*2.302585092994046);}
/*@*/
double log2(double x){int n;double a;if(x<=0)return log(x);a=frexp(x,&n);return n-1+log(2*a)*1.4426950408889634;}
/*@*/
double log1p(double x){double a=1+x;if(a==1)return x;if(x<=-1||a==__rcc_inf)return log(a);return log(a)*(x/(a-1));}
/*@*/
double logp1(double x){return log1p(x);}
/*@*/
double log2p1(double x){return log1p(x)*1.4426950408889634;}
/*@*/
double log10p1(double x){return log1p(x)*0.4342944819032518;}
/*@*/
int ilogb(double x){int n;if(x==0)return -2147483647-1;if(x!=x||fabs(x)==__rcc_inf)return 2147483647;frexp(x,&n);return n-1;}
/*@*/
long llogb(double x){
    if(!x)return -9223372036854775807L-1;
    if(x!=x||fabs(x)==__rcc_inf)return 9223372036854775807L;
    return ilogb(x);
}
/*@*/
double logb(double x){return x==0?-__rcc_inf:!__rcc_classify(x)?x:fabs(x)==__rcc_inf?fabs(x):(double)ilogb(x);}
/*@*/
double scalbn(double x,int n){return ldexp(x,n);}
/*@*/
double scalbln(double x,long n){return ldexp(x,n>2100?2101:n< -2100?-2101:n);}
/*@*/
double hypot(double x,double y){
    double a=fabs(x),b=fabs(y),r;
    if(a==__rcc_inf||b==__rcc_inf)return __rcc_inf;
    if(a<b){r=a;a=b;b=r;}if(!a)return b;r=b/a;return a*sqrt(1+r*r);
}
/*@*/
double cbrt(double x){
    double a=fabs(x),v;int i;
    if(!x||a==__rcc_inf)return x;v=exp(log(a)/3);
    for(i=0;i<3;i++)v=(2*v+a/(v*v))/3;return copysign(v,x);
}
/*@*/
double asinh(double x){double a=fabs(x);return copysign(a>1e150?log(a)+0.6931471805599453:log1p(a+a*a/(1+hypot(1,a))),x);}
/*@*/
double acosh(double x){return x>1e150?log(x)+0.6931471805599453:log(x+sqrt(x-1)*sqrt(x+1));}
/*@*/
double atanh(double x){return 0.5*(log1p(x)-log1p(-x));}
/*@*/
double sinpi(double x){double y=fmod(x,2);if(y==0||fabs(y)==1)return copysign(0,x);return sin(y*3.141592653589793);}
/*@*/
double cospi(double x){return sinpi(0.5-fmod(x,2));}
/*@*/
double tanpi(double x){return sinpi(x)/cospi(x);}
/*@*/
double asinpi(double x){return asin(x)/3.141592653589793;}
/*@*/
double acospi(double x){return acos(x)/3.141592653589793;}
/*@*/
double atanpi(double x){return atan(x)/3.141592653589793;}
/*@*/
double atan2pi(double y,double x){return atan2(y,x)/3.141592653589793;}
/*@*/
double rsqrt(double x){return 1.0/sqrt(x);}
/*@*/
double pown(double x,long n){
    unsigned long k=n<0?0UL-(unsigned long)n:(unsigned long)n;double r=1;
    if(n<0)x=1/x;while(k){if(k&1)r*=x;k>>=1;if(k)x*=x;}return r;
}
/*@*/
double powr(double x,double y){return x<0||(!x&&!y)?__rcc_nan:pow(x,y);}
/*@*/
double rootn(double x,long n){
    if(!n||(x<0&&!(n&1)))return __rcc_nan;
    if(n==2)return sqrt(x);if(n==3)return cbrt(x);return copysign(pow(fabs(x),1.0/n),x);
}
/*@*/
double compoundn(double x,long n){if(x< -1)return __rcc_nan;if(fabs(x)<1e-8)return exp(n*log1p(x));return pown(1+x,n);}

/*@*/
int __rcc_unlocked_fwide(FILE *f,int mode){
    if(!f->orientation&&mode){f->orientation=mode>0?1:-1;f->utf8=__rcc_utf8;}
    return f->orientation;
}
/*@*/
int fwide(FILE *f,int mode){
    int result;__rcc_flock(f);
    result=__rcc_unlocked_fwide(f,mode);
    __rcc_funlock(f);return result;
}
/*@*/
wint_t __rcc_unlocked_fgetwc(FILE *f){
    int c;char b;mbstate_t st=0;size_t k;wchar_t w;
    if(__rcc_unlocked_fwide(f,1)<0)return ~0U;
    if(f->push){c=f->push-1;f->push=0;return c;}
    do{
        if(!__rcc_input(f,&b,1)){
            if(st){__rcc_errno=84;f->bad=1;}
            return ~0U;
        }
        k=__rcc_decode(&w,&b,1,&st,f->utf8);
    }while(k==(size_t)-2);
    if(k==(size_t)-1){f->bad=1;return ~0U;}
    return w;
}
/*@*/
wint_t fgetwc(FILE *f){
    wint_t result;__rcc_flock(f);
    result=__rcc_unlocked_fgetwc(f);
    __rcc_funlock(f);return result;
}
/*@*/
wint_t getwc(FILE *f){return fgetwc(f);}
/*@*/
wint_t getwchar(void){return fgetwc(&__in);}
/*@*/
wint_t __rcc_unlocked_fputwc(wchar_t c,FILE *f){
    char b[4];size_t k;
    if(__rcc_unlocked_fwide(f,1)<0)return ~0U;
    k=__rcc_encode(b,c,f->utf8);
    if(k==(size_t)-1){f->bad=1;return ~0U;}
    return __rcc_output(f,b,k)==k?(wint_t)c:~0U;
}
/*@*/
wint_t fputwc(wchar_t c,FILE *f){
    wint_t result;__rcc_flock(f);
    result=__rcc_unlocked_fputwc(c,f);
    __rcc_funlock(f);return result;
}
/*@*/
wint_t putwc(wchar_t c,FILE *f){return fputwc(c,f);}
/*@*/
wint_t putwchar(wchar_t c){return fputwc(c,&__out);}
/*@*/
wint_t __rcc_unlocked_ungetwc(wint_t c,FILE *f){
    if(c==~0U||__rcc_unlocked_fwide(f,1)<0||f->push||c>(f->utf8?0x10ffffU:127U)||c-0xd800U<0x800U)return ~0U;
    f->push=c+1;f->eof=0;return c;
}
/*@*/
wint_t ungetwc(wint_t c,FILE *f){
    wint_t result;__rcc_flock(f);
    result=__rcc_unlocked_ungetwc(c,f);
    __rcc_funlock(f);return result;
}
/*@*/
wchar_t *__rcc_unlocked_fgetws(wchar_t *s,int n,FILE *f){
    int i=0;wint_t c;
    if(n<=0||__rcc_unlocked_fwide(f,1)<0)return 0;
    while(i+1<n){
        c=__rcc_unlocked_fgetwc(f);
        if(c==~0U){if(f->bad||!i)return 0;break;}
        s[i++]=c;if(c=='\n')break;
    }
    s[i]=0;return s;
}
/*@*/
wchar_t *fgetws(wchar_t *s,int n,FILE *f){
    wchar_t *result;__rcc_flock(f);
    result=__rcc_unlocked_fgetws(s,n,f);
    __rcc_funlock(f);return result;
}
/*@*/
int __rcc_unlocked_fputws(const wchar_t *s,FILE *f){
    if(fwide(f,1)<0)return -1;
    while(*s)if(__rcc_unlocked_fputwc(*s++,f)==~0U)return -1;
    return 0;
}
/*@*/
int fputws(const wchar_t *s,FILE *f){
    int result;__rcc_flock(f);
    result=__rcc_unlocked_fputws(s,f);
    __rcc_funlock(f);return result;
}
/*@*/
char *__rcc_numeric_prefix(const wchar_t *s){
    size_t i,n=0;
    char *r;
    while(iswspace(s[n]))n++;
    while(s[n]&&(unsigned)s[n]<128)n++;
    r=malloc(n+1);
    if(!r)return 0;
    for(i=0;i<n;i++)r[i]=(unsigned)s[i]<128?s[i]:32;
    r[n]=0;return r;
}
/*@*/
size_t wcsftime(wchar_t *dst,size_t cap,const wchar_t *fmt,const struct tm *t){
    char spec[4],tmp[128];size_t n=0,i,k;
    if(!cap)return 0;
    while(*fmt){
        if(*fmt!='%'){
            if(n+1>=cap)return 0;
            dst[n++]=*fmt++;
        }else{
            fmt++;spec[0]='%';k=1;
            if(*fmt=='E'||*fmt=='O')spec[k++]=*fmt++;
            if(!*fmt||(unsigned)*fmt>127)return 0;
            spec[k++]=*fmt++;spec[k]=0;
            k=strftime(tmp,sizeof tmp,spec,t);
            if(k>=cap-n)return 0;
            for(i=0;i<k;i++)dst[n++]=(unsigned char)tmp[i];
        }
    }
    dst[n]=0;return n;
}
/*@*/
int __rcc_wemit(FILE *f,wchar_t *dst,size_t cap,size_t i,wchar_t c){
    if(f)return fputwc(c,f)!=~0U;
    if(i+1>=cap)return 0;
    dst[i]=c;return 1;
}
/*@*/
int __rcc_unlocked_wformat(FILE *f,wchar_t *dst,size_t cap,const wchar_t *fmt,va_list ap){
    size_t n=0,i,used;
    int len,width,prec,left,modifier,idx,multibyte;
    mbstate_t state=0;
    char spec[80],buf[512],*s,*dynamic;
    const wchar_t *start,*ws;
    va_list begin;wchar_t c,one[2];
    if(f&&fwide(f,1)<0)return -1;
    if(!f&&!cap)return -1;
    while(*fmt){
        if(*fmt!='%'||fmt[1]=='%'){
            if(*fmt=='%')fmt++;
            if(!__rcc_wemit(f,dst,cap,n++,*fmt++))return -1;
            continue;
        }
        start=fmt++;begin=ap;left=0;width=0;prec=-1;modifier=0;
        while(*fmt&&wcschr(L"-+ #0",*fmt)){if(*fmt=='-')left=1;fmt++;}
        if(*fmt=='*'){width=*(int *)ap;ap-=8;fmt++;if(width<0){left=1;width=-width;}}
        else while(iswdigit(*fmt))width=width*10+*fmt++-'0';
        if(*fmt=='.'){
            fmt++;prec=0;
            if(*fmt=='*'){prec=*(int *)ap;ap-=8;fmt++;}
            else while(iswdigit(*fmt))prec=prec*10+*fmt++-'0';
        }
        if(*fmt=='h'){modifier=-1;fmt++;if(*fmt=='h'){modifier=-2;fmt++;}}
        else if(*fmt=='w'){fmt++;modifier=__rcc_wwidth(&fmt);}
        else if(*fmt&&wcschr(L"ljztL",*fmt)){modifier=1;if(*fmt=='l'&&fmt[1]=='l')fmt++;fmt++;}
        if(!*fmt||modifier==-3)return -1;
        c=*fmt++;ws=0;s=buf;dynamic=0;multibyte=0;
        if(c=='n'){
            if(modifier==1)**(long **)ap=n;
            else if(modifier==-2)**(signed char **)ap=n;
            else if(modifier==-1)**(short **)ap=n;
            else **(int **)ap=n;
            ap-=8;continue;
        }
        if(c=='s'||c=='c'){
            if(c=='s'){
                len=0;
                if(modifier==1){
                    ws=*(const wchar_t **)ap;
                    while((prec<0||len<prec)&&ws[len])len++;
                }else{
                    s=*(char **)ap;
                    multibyte=1;i=0;
                    while((prec<0||len<prec)&&s[i]){
                        used=__rcc_decode(0,s+i,4,&state,__rcc_utf8);
                        if(used>4)return -1;
                        i+=used;len++;
                    }
                }
            }else{
                if(modifier==1)one[0]=*(int *)ap;
                else{
                    one[0]=btowc(*(unsigned char *)ap);
                    if(one[0]==-1){__rcc_errno=84;return -1;}
                }
                one[1]=0;ws=one;len=1;
            }
            ap-=8;
        }else{
            used=fmt-start;if(used>=sizeof spec)return -1;
            for(i=0;i<used;i++)spec[i]=start[i];spec[used]=0;
            len=__format(0,buf,spec,begin,sizeof buf);
            if(len<0)return -1;
            if(len>=sizeof buf){
                dynamic=malloc((size_t)len+1);if(!dynamic)return -1;
                __format(0,dynamic,spec,begin,(size_t)len+1);s=dynamic;
            }
            ap-=8;width=0;
        }
        if(!left)while(width>len){if(!__rcc_wemit(f,dst,cap,n++,' '))return -1;width--;}
        for(idx=0;idx<len;idx++){
            if(multibyte){
                used=__rcc_decode(&c,s,4,&state,__rcc_utf8);
                if(used>4)return -1;
                s+=used;
            }else c=ws?ws[idx]:(unsigned char)s[idx];
            if(!__rcc_wemit(f,dst,cap,n++,c)){free(dynamic);return -1;}
        }
        free(dynamic);
        if(left)while(width>len){if(!__rcc_wemit(f,dst,cap,n++,' '))return -1;width--;}
    }
    if(!f)dst[n]=0;return n;
}
/*@*/
int __rcc_wformat(FILE *f,wchar_t *dst,size_t cap,const wchar_t *fmt,va_list ap){
    int result;__rcc_flock(f);
    result=__rcc_unlocked_wformat(f,dst,cap,fmt,ap);
    __rcc_funlock(f);return result;
}
/*@*/
int fwprintf(FILE *f,const wchar_t *fmt,...){return __rcc_wformat(f,0,0,fmt,__rcc_va());}
/*@*/
int wprintf(const wchar_t *fmt,...){return __rcc_wformat(&__out,0,0,fmt,__rcc_va());}
/*@*/
int swprintf(wchar_t *dst,size_t cap,const wchar_t *fmt,...){return __rcc_wformat(0,dst,cap,fmt,__rcc_va());}
/*@*/
int vfwprintf(FILE *f,const wchar_t *fmt,va_list ap){return __rcc_wformat(f,0,0,fmt,ap);}
/*@*/
int vwprintf(const wchar_t *fmt,va_list ap){return __rcc_wformat(&__out,0,0,fmt,ap);}
/*@*/
int vswprintf(wchar_t *dst,size_t cap,const wchar_t *fmt,va_list ap){return __rcc_wformat(0,dst,cap,fmt,ap);}
/*@*/
int __rcc_unlocked_wscan(FILE *f,const wchar_t *s,const wchar_t *fmt,va_list ap){
    int n;char *format;size_t i;
    if(f&&fwide(f,1)<0)return -1;
    format=malloc(wcslen(fmt)+1);if(!format)return -1;
    for(i=0;fmt[i];i++)format[i]=(unsigned)fmt[i]<128?fmt[i]:iswspace(fmt[i])?32:127;
    format[i]=0;
    n=__scan(f,0,format,ap,s,fmt);free(format);return n;
}
/*@*/
int __rcc_wscan(FILE *f,const wchar_t *s,const wchar_t *fmt,va_list ap){
    int result;__rcc_flock(f);
    result=__rcc_unlocked_wscan(f,s,fmt,ap);
    __rcc_funlock(f);return result;
}
/*@*/
int fwscanf(FILE *f,const wchar_t *fmt,...){return __rcc_wscan(f,0,fmt,__rcc_va());}
/*@*/
int wscanf(const wchar_t *fmt,...){return __rcc_wscan(&__in,0,fmt,__rcc_va());}
/*@*/
int swscanf(const wchar_t *s,const wchar_t *fmt,...){return __rcc_wscan(0,s,fmt,__rcc_va());}
/*@*/
int vfwscanf(FILE *f,const wchar_t *fmt,va_list ap){return __rcc_wscan(f,0,fmt,ap);}
/*@*/
int vwscanf(const wchar_t *fmt,va_list ap){return __rcc_wscan(&__in,0,fmt,ap);}
/*@*/
int vswscanf(const wchar_t *s,const wchar_t *fmt,va_list ap){return __rcc_wscan(0,s,fmt,ap);}
/*@*/
int __rcc_width(const char **p){
    const char *s=*p;int fast=*s=='f',bits=0;
    if(fast)s++;
    while(*s>='0'&&*s<='9'){if(bits>64)return -3;bits=bits*10+*s++-'0';}
    *p=s;
    if(bits==8)return -2;
    if(bits==16)return fast?0:-1;
    if(bits==32)return 0;
    if(bits==64)return 1;
    return -3;
}
/*@*/
int __rcc_wwidth(const wchar_t **p){
    const wchar_t *s=*p;int fast=*s=='f',bits=0;
    if(fast)s++;
    while(*s>='0'&&*s<='9'){if(bits>64)return -3;bits=bits*10+*s++-'0';}
    *p=s;
    if(bits==8)return -2;
    if(bits==16)return fast?0:-1;
    if(bits==32)return 0;
    if(bits==64)return 1;
    return -3;
}
/*@*/
long wcstol(const wchar_t *s,wchar_t **end,int base){
    char *text=__rcc_numeric_prefix(s),*at;
    long result;
    if(!text){if(end)*end=(wchar_t *)s;return 0;}
    result=strtol(text,&at,base);
    if(end)*end=(wchar_t *)s+(at-text);
    free(text);return result;
}
/*@*/
long long wcstoll(const wchar_t *s,wchar_t **end,int base){
    char *text=__rcc_numeric_prefix(s),*at;
    long long result;
    if(!text){if(end)*end=(wchar_t *)s;return 0;}
    result=strtoll(text,&at,base);
    if(end)*end=(wchar_t *)s+(at-text);
    free(text);return result;
}
/*@*/
unsigned long wcstoul(const wchar_t *s,wchar_t **end,int base){
    char *text=__rcc_numeric_prefix(s),*at;
    unsigned long result;
    if(!text){if(end)*end=(wchar_t *)s;return 0;}
    result=strtoul(text,&at,base);
    if(end)*end=(wchar_t *)s+(at-text);
    free(text);return result;
}
/*@*/
unsigned long long wcstoull(const wchar_t *s,wchar_t **end,int base){
    char *text=__rcc_numeric_prefix(s),*at;
    unsigned long long result;
    if(!text){if(end)*end=(wchar_t *)s;return 0;}
    result=strtoull(text,&at,base);
    if(end)*end=(wchar_t *)s+(at-text);
    free(text);return result;
}
/*@*/
long wcstoimax(const wchar_t *s,wchar_t **end,int base){
    char *text=__rcc_numeric_prefix(s),*at;
    long result;
    if(!text){if(end)*end=(wchar_t *)s;return 0;}
    result=strtoimax(text,&at,base);
    if(end)*end=(wchar_t *)s+(at-text);
    free(text);return result;
}
/*@*/
unsigned long wcstoumax(const wchar_t *s,wchar_t **end,int base){
    char *text=__rcc_numeric_prefix(s),*at;
    unsigned long result;
    if(!text){if(end)*end=(wchar_t *)s;return 0;}
    result=strtoumax(text,&at,base);
    if(end)*end=(wchar_t *)s+(at-text);
    free(text);return result;
}
/*@*/
double wcstod(const wchar_t *s,wchar_t **end){
    char *text=__rcc_numeric_prefix(s),*at;
    double result;
    if(!text){if(end)*end=(wchar_t *)s;return 0;}
    result=strtod(text,&at);
    if(end)*end=(wchar_t *)s+(at-text);
    free(text);return result;
}
/*@*/
float wcstof(const wchar_t *s,wchar_t **end){
    char *text=__rcc_numeric_prefix(s),*at;
    float result;
    if(!text){if(end)*end=(wchar_t *)s;return 0;}
    result=strtof(text,&at);
    if(end)*end=(wchar_t *)s+(at-text);
    free(text);return result;
}
/*@*/
long double wcstold(const wchar_t *s,wchar_t **end){
    char *text=__rcc_numeric_prefix(s),*at;
    long double result;
    if(!text){if(end)*end=(wchar_t *)s;return 0;}
    result=strtold(text,&at);
    if(end)*end=(wchar_t *)s+(at-text);
    free(text);return result;
}
/*@*/
size_t memalignment(const void *p){size_t n=(size_t)p;return n&(0UL-n);}
/*@*/
int strfromd(char *s,size_t n,const char *fmt,double x){return snprintf(s,n,fmt,x);}
/*@*/
int strfromf(char *s,size_t n,const char *fmt,float x){return snprintf(s,n,fmt,(double)x);}
/*@*/
int strfroml(char *s,size_t n,const char *fmt,long double x){return snprintf(s,n,fmt,x);}
/*@*/
void __rcc_unreachable(void){__exit(134);}
/*@*/
int __rcc_iseqsig(double x,double y){
    if(x!=x||y!=y){feraiseexcept(1);return 0;}
    return x==y;
}
/*@*/
int __rcc_issignalingf(float x){
    union {float f;unsigned u;} v;v.f=x;
    return (v.u&0x7fc00000U)==0x7f800000U&&(v.u&0x3fffffU)!=0;
}
/*@*/
int __rcc_issignaling(double x){
    union {double d;unsigned long u;} v;v.d=x;
    return (v.u&0x7ff8000000000000UL)==0x7ff0000000000000UL&&(v.u&0x7ffffffffffffUL)!=0;
}
/*@*/
double __rcc_fromfp(double x,int rnd,unsigned width,int uns,int exact){
    double n,limit;
    int old=fetestexcept(32),bad=0;
    if(rnd==0)n=ceil(x);
    else if(rnd==1)n=floor(x);
    else if(rnd==2)n=trunc(x);
    else if(rnd==3)n=round(x);
    else if(rnd==4)n=roundeven(x);
    else{n=0;bad=1;}
    if(!width||n!=n||fabs(n)==__rcc_inf)bad=1;
    else if(width<=1024){
        if(width==1024&&uns){if(n<0)bad=1;}
        else{
            limit=ldexp(1,(int)width-!uns);
            if(n>=limit||n<(uns?0:-limit))bad=1;
        }
    }else if(uns&&n<0)bad=1;
    if(!old)feclearexcept(32);
    if(bad){__rcc_errno=33;feraiseexcept(1);return __rcc_nan;}
    if(exact&&n!=x)feraiseexcept(32);
    return n;
}
/*@*/
double fromfp(double x,int r,unsigned w){return __rcc_fromfp(x,r,w,0,0);}
/*@*/
double ufromfp(double x,int r,unsigned w){return __rcc_fromfp(x,r,w,1,0);}
/*@*/
double fromfpx(double x,int r,unsigned w){return __rcc_fromfp(x,r,w,0,1);}
/*@*/
double ufromfpx(double x,int r,unsigned w){return __rcc_fromfp(x,r,w,1,1);}
/*@*/
float modff(float x,float *whole){double i,r=modf(x,&i);*whole=i;return r;}
/*@*/
long double modfl(long double x,long double *whole){double i,r=modf(x,&i);*whole=i;return r;}
/*@*/
double nextup(double x){return nextafter(x,__rcc_inf);}
/*@*/
double nextdown(double x){return nextafter(x,-__rcc_inf);}
/*@*/
float nextupf(float x){return nextafterf(x,__rcc_inf);}
/*@*/
float nextdownf(float x){return nextafterf(x,-__rcc_inf);}
/*@*/
double nexttoward(double x,long double y){return nextafter(x,y);}
/*@*/
float nexttowardf(float x,long double y){
    if(x!=x||y!=y)return x+y;
    if(x==y)return y;
    return y>x?nextupf(x):nextdownf(x);
}
/*@*/
double __rcc_remquo(double x,double y,int *quo,int nearest){
    double a=fabs(x),b=fabs(y),v;
    unsigned q=0;
    int k=0;
    *quo=0;
    if(x!=x||y!=y)return x+y;
    if(!b||a==__rcc_inf){__rcc_errno=33;return __rcc_nan;}
    if(!a||b==__rcc_inf)return x;
    v=b;
    while(v<=a-v){v*=2;k++;}
    for(;;){
        q=(q<<1)&127U;
        if(a>=v){a-=v;q++;}
        if(!k)break;
        k--;v*=0.5;
    }
    if(nearest&&(a>b-a||(a==b-a&&(q&1U)))){a-=b;q=(q+1U)&127U;}
    *quo=(x<0)!=(y<0)?-(int)q:(int)q;
    return x<0?-a:a;
}
/*@*/
double remquo(double x,double y,int *quo){return __rcc_remquo(x,y,quo,1);}
/*@*/
double nan(const char *tag){return __rcc_quiet_nan(__rcc_nan_tag(tag,strlen(tag)),0);}
/*@*/
float nanf(const char *tag){return __rcc_quiet_nan(__rcc_nan_tag(tag,strlen(tag)),1);}
/*@*/
long double nanl(const char *tag){return nan(tag);}
/*@*/
int totalorder(const double *x,const double *y){
    unsigned long a,b;
    memcpy(&a,x,8);memcpy(&b,y,8);
    a^=(a>>63)?~0UL:1UL<<63;b^=(b>>63)?~0UL:1UL<<63;
    return a<=b;
}
/*@*/
int totalorderf(const float *x,const float *y){
    unsigned a,b;
    memcpy(&a,x,4);memcpy(&b,y,4);
    a^=(a>>31)?~0U:1U<<31;b^=(b>>31)?~0U:1U<<31;
    return a<=b;
}
/*@*/
int totalorderl(const long double *x,const long double *y){return totalorder((const double *)x,(const double *)y);}
/*@*/
int totalordermag(const double *x,const double *y){
    unsigned long a,b;memcpy(&a,x,8);memcpy(&b,y,8);return (a<<1)<=(b<<1);
}
/*@*/
int totalordermagf(const float *x,const float *y){
    unsigned a,b;memcpy(&a,x,4);memcpy(&b,y,4);return (a<<1)<=(b<<1);
}
/*@*/
int totalordermagl(const long double *x,const long double *y){return totalordermag((const double *)x,(const double *)y);}
/*@*/
int canonicalize(double *r,const double *p){
    unsigned long a;memcpy(&a,p,8);
    if((a&0x7ff8000000000000UL)==0x7ff0000000000000UL&&(a&0x7ffffffffffffUL)){
        a|=0x8000000000000UL;feraiseexcept(1);
    }
    memcpy(r,&a,8);return 0;
}
/*@*/
int canonicalizef(float *r,const float *p){
    unsigned a;memcpy(&a,p,4);
    if((a&0x7fc00000U)==0x7f800000U&&(a&0x3fffffU)){
        a|=0x400000U;feraiseexcept(1);
    }
    memcpy(r,&a,4);return 0;
}
/*@*/
int canonicalizel(long double *r,const long double *p){return canonicalize((double *)r,(const double *)p);}
/*@*/
double getpayload(const double *x){
    unsigned long a;memcpy(&a,x,8);
    return (a<<1)>0xffe0000000000000UL?(double)(a&0x7ffffffffffffUL):-1.0;
}
/*@*/
float getpayloadf(const float *x){
    unsigned a;memcpy(&a,x,4);
    return (a<<1)>0xff000000U?(float)(a&0x3fffffU):-1.0f;
}
/*@*/
long double getpayloadl(const long double *x){return getpayload((const double *)x);}
/*@*/
int __rcc_payload(void *dst,double payload,int single,int signal_nan){
    unsigned long x=0;
    int ok=payload>=(signal_nan?1:0)&&payload<(single?0x1p22:0x1p51)&&payload==(long)payload;
    if(ok){
        x=single?0x7f800000UL:0x7ff0000000000000UL;
        if(!signal_nan)x|=single?0x400000UL:0x8000000000000UL;
        x|=(unsigned long)payload;
    }
    memcpy(dst,&x,single?4:8);return !ok;
}
/*@*/
int setpayload(double *dst,double pl){return __rcc_payload(dst,pl,0,0);}
/*@*/
int setpayloadf(float *dst,float pl){return __rcc_payload(dst,pl,1,0);}
/*@*/
int setpayloadl(long double *dst,long double pl){return __rcc_payload(dst,pl,0,0);}
/*@*/
int setpayloadsig(double *dst,double pl){return __rcc_payload(dst,pl,0,1);}
/*@*/
int setpayloadsigf(float *dst,float pl){return __rcc_payload(dst,pl,1,1);}
/*@*/
int setpayloadsigl(long double *dst,long double pl){return __rcc_payload(dst,pl,0,1);}
/*@*/
void __rcc_limb(unsigned *a,int offset,unsigned long x){
    int i=offset/32,shift=offset%32;
    unsigned long lo=(unsigned)x,hi=x>>32;
    a[i]|=(unsigned)(lo<<shift);
    a[i+1]|=(unsigned)((hi<<shift)|(lo>>(32-shift)));
    a[i+2]|=(unsigned)(hi>>(32-shift));
}
/*@*/
unsigned long __rcc_sig(double x,int *exp){
    union {double d;unsigned long u;} v;
    int e;
    v.d=x;e=(int)(v.u>>52)&2047;
    *exp=e?e-1075:-1074;
    return (v.u&0xfffffffffffffUL)|(e?0x10000000000000UL:0UL);
}
/*@*/
double __rcc_fused(double x,double y,double z,int single){
    unsigned a[133]={0},b[133]={0},*p=a,*q=b;
    int xe,ye,ze,i,high,drop,guard,sticky,exp,sign,opposite;
    int mode=fegetround(),precision=single?24:53,bias=single?127:1023;
    unsigned long xm,ym,zm,lo,hi,middle,carry=0,r;
    if(x!=x||y!=y||z!=z||fabs(x)==__rcc_inf||fabs(y)==__rcc_inf)return x*y+z;
    if(fabs(z)==__rcc_inf)return z;
    sign=__rcc_signbit(x)^__rcc_signbit(y);
    opposite=sign!=__rcc_signbit(z);
    xm=__rcc_sig(x,&xe);ym=__rcc_sig(y,&ye);zm=__rcc_sig(z,&ze);
    lo=(unsigned long)(unsigned)xm*(unsigned)ym;
    middle=(xm>>32)*(unsigned)ym+(ym>>32)*(unsigned)xm+(lo>>32);
    hi=(xm>>32)*(ym>>32)+(middle>>32);
    __rcc_limb(a,2148+xe+ye,(middle<<32)|(unsigned)lo);
    __rcc_limb(a,2148+xe+ye+64,hi);
    __rcc_limb(b,2148+ze,zm);
    if(opposite){
        i=132;while(i>=0&&a[i]==b[i])i--;
        if(i<0)return mode==8192?-0.0:0.0;
        if(a[i]<b[i]){p=b;q=a;sign=!sign;}
        for(i=0;i<133;i++){
            r=(unsigned long)p[i]-q[i]-carry;p[i]=r;carry=r>>63;
        }
    }else{
        for(i=0;i<133;i++){
            r=(unsigned long)p[i]+q[i]+carry;p[i]=r;carry=r>>32;
        }
    }
    i=132;while(i>=0&&!p[i])i--;
    if(i<0)return sign?-0.0:0.0;
    high=32*i+31;while(!((p[i]>>(high%32))&1))high--;
    exp=high-2148;
    drop=(exp<1-bias?1-bias:exp)+2148-(precision-1);
    r=0;
    for(i=high;i>=drop;i--)r=(r<<1)|((p[i/32]>>(i%32))&1U);
    i=drop-1;guard=(p[i/32]>>(i%32))&1U;
    sticky=(p[i/32]&((1U<<(i%32))-1U))!=0;
    for(i=i/32-1;i>=0&&!sticky;i--)sticky=p[i]!=0;
    return __rcc_pack(sign,single,exp,r,guard,sticky,mode);
}
/*@*/
double fma(double x,double y,double z){return __rcc_fused(x,y,z,0);}
/*@*/
float fmaf(float x,float y,float z){return __rcc_fused(x,y,z,1);}
/*@*/
float ffma(double x,double y,double z){return __rcc_fused(x,y,z,1);}
/*@*/
float fadd(double x,double y){return ffma(x,1,y);}
/*@*/
float fsub(double x,double y){return ffma(x,1,-y);}
/*@*/
float fmul(double x,double y){return ffma(x,y,__rcc_signbit(x)!=__rcc_signbit(y)?-0.0:0.0);}
/*@*/
float fdiv(double x,double y){return (float)(x/y);}
/*@*/
float fsqrt(double x){return (float)sqrt(x);}
/*@*/
double __rcc_erf(double x,int complement){
    double a=fabs(x),s=1,t=1,v;
    int n;
    if(x!=x)return x;
    if(a<1.5){
        v=2*a*a;
        for(n=3;n<101;n+=2){
            t*=v/n;s+=t;
            if(t<0x1p-56)break;
        }
        v=1.1283791670955125739*x*exp(-a*a)*s;
        return complement?1-v:v;
    }
    if(a>=28)v=0;
    else{
        s=0;
        for(n=a>5?30:128;n>0;n--)s=(0.5*n)/(a+s);
        v=0.56418958354775628695*exp(-a*a)/(a+s);
    }
    return complement?(x<0?2-v:v):copysign(1-v,x);
}
/*@*/
double erf(double x){return __rcc_erf(x,0);}
/*@*/
double erfc(double x){return __rcc_erf(x,1);}
/*@*/
double lgamma(double x){
    double t,u,s,prod=1;
    if(x!=x||fabs(x)==__rcc_inf)return fabs(x);
    if(x==1||x==2)return 0;
    if(x<=0){
        if(x==floor(x)){__rcc_errno=34;return __rcc_inf;}
        return 1.1447298858494001741-log(fabs(sinpi(x)))-lgamma(1-x);
    }
    while(x<10){prod*=x;x++;}
    t=1/x;u=t*t;
    s=-3617.0/122400;
    s=1.0/156+s*u;s=-691.0/360360+s*u;s=1.0/1188+s*u;
    s=-1.0/1680+s*u;s=1.0/1260+s*u;s=-1.0/360+s*u;s=1.0/12+s*u;
    return (x-0.5)*log(x)-x+0.9189385332046727418+t*s-log(prod);
}
/*@*/
double tgamma(double x){
    double r=1;
    if(x!=x||x==__rcc_inf)return x;
    if(!x){__rcc_errno=34;return copysign(__rcc_inf,x);}
    if(x==floor(x)){
        if(x<0){__rcc_errno=33;return __rcc_nan;}
        if(x>171){__rcc_errno=34;return __rcc_inf;}
        while(x>1)r*=--x;
        return r;
    }
    if(x==0.5)return 1.7724538509055160273;
    if(x==-0.5)return -3.5449077018110320546;
    r=exp(lgamma(x));
    return x<0&&sinpi(x)<0?-r:r;
}

/*@*/
void atomic_thread_fence(memory_order order){__rcc_atomic_fence();}
/*@*/
void atomic_signal_fence(memory_order order){__rcc_atomic_signal_fence();}
/*@*/
bool atomic_flag_test_and_set(volatile atomic_flag *p){return __rcc_atomic_exchange(&p->__state,true);}
/*@*/
bool atomic_flag_test_and_set_explicit(volatile atomic_flag *p,memory_order order){return __rcc_atomic_exchange(&p->__state,true);}
/*@*/
void atomic_flag_clear(volatile atomic_flag *p){__rcc_atomic_store(&p->__state,false);}
/*@*/
void atomic_flag_clear_explicit(volatile atomic_flag *p,memory_order order){__rcc_atomic_store(&p->__state,false);}

/*@*/
void __rcc_tls_register(void *base,size_t n,size_t align){
    struct __tls *h=(struct __tls *)base-1;
    if(align>__tls_align)__tls_align=align;
    h->offset=(__tls_bytes+align-1)&(0UL-align);
    h->size=n;h->next=__templates;__templates=h;
    __tls_bytes=h->offset+n;
    __rcc_bytes_copy((char *)base+n,base,n);
}
/*@*/
struct __thread *__rcc_self(void){
    unsigned long addr=__rcc_thread_id();
    return addr==16?&__primary:(struct __thread *)addr;
}
/*@*/
thrd_t thrd_current(void){return __rcc_self()->token;}
/*@*/
int thrd_equal(thrd_t a,thrd_t b){return a==b;}
/*@*/
void __rcc_lock(_Atomic int *lock){while(__rcc_atomic_exchange(lock,1))__rcc_yield();}
/*@*/
void __rcc_thread_main(unsigned long address){
    struct __thread *t=(struct __thread *)address;
    while(t->state<0)__rcc_yield();
    __rcc_setfp(t->fp);
    thrd_exit(t->start(t->arg));
}
/*@*/
void __rcc_reap(struct __thread *t){
    if(t==&__primary)return;
    free(t->values);t->values=0;t->count=0;
    free(t->tls);t->tls=0;
    if(t->stack){
        if(__rcc_parallel()==1)__rcc_unmap((char *)t->stack-524288,524288);
        else if(!__rcc_parallel())free((char *)t->stack-24576);
    }
    t->stack=0;t->state=0;
}
/*@*/
int thrd_create(thrd_t *out,thrd_start_t start,void *arg){
    struct __thread *t;
    struct __tls *h;
    char *stack;
    __rcc_lock(&__tasks_lock);
    for(t=__primary.next;t;t=t->next){
        if(t->state==3&&!t->running)__rcc_reap(t);
        if(!t->state)break;
    }
    if(!t){
        t=calloc(1,sizeof *t);
        if(!t){__tasks_lock=0;return thrd_nomem;}
        t->next=__primary.next;__primary.next=t;
    }
    t->token=++__thread_id;t->state=-1;
    __tasks_lock=0;
    if(__tls_bytes){
        t->tls=aligned_alloc(__tls_align,(__tls_bytes+__tls_align-1)&(0UL-__tls_align));
        if(!t->tls){t->state=0;return thrd_nomem;}
        for(h=__templates;h;h=h->next)
            __rcc_bytes_copy((char *)t->tls+h->offset,(char *)(h+1)+h->size,h->size);
    }
    if(__rcc_parallel()==2)t->stack=t->context;
    else{
        size_t bytes=__rcc_parallel()?524288:24576;
        stack=__rcc_parallel()?(char *)__rcc_map(bytes):malloc(bytes);
        if(!stack){__rcc_reap(t);return thrd_nomem;}
        t->stack=stack+bytes;
    }
    t->start=start;t->arg=arg;t->context[0]=0;
    t->fp=__rcc_getfp();
    t->running=1;
    ++__live;
    if(__rcc_parallel()&&__rcc_spawn(__rcc_thread_main,(unsigned long)t,t->stack,&t->running)<0){
        --__live;t->running=0;__rcc_reap(t);return thrd_error;
    }
    if(!__rcc_parallel())__rcc_scheduler(thrd_yield);
    *out=t->token;t->state=1;
    return thrd_success;
}
/*@*/
void thrd_yield(void){
    struct __thread *from,*t;
    if(__rcc_parallel()){__rcc_yield();return;}
    from=__rcc_self();t=from;
    do{t=t->next?t->next:&__primary;}while(t!=from&&!t->running);
    if(t!=from)__rcc_context(from->context,t->context,t->stack,t==&__primary?16:(unsigned long)t,__rcc_thread_main);
}
/*@*/
struct __thread *__rcc_claim(thrd_t id,int state){
    struct __thread *t;
    __rcc_lock(&__tasks_lock);
    for(t=&__primary;t;t=t->next){
        if(t->token==id&&t->state==1){t->state=state;break;}
    }
    __tasks_lock=0;
    return t;
}
/*@*/
int thrd_detach(thrd_t id){return __rcc_claim(id,3)?thrd_success:thrd_error;}
/*@*/
int thrd_join(thrd_t id,int *res){
    struct __thread *t;
    int tid;
    if(id==thrd_current()||!(t=__rcc_claim(id,2)))return thrd_error;
    while((tid=t->running)!=0){
        if(__rcc_parallel()&&t!=&__primary)__rcc_wait_thread(&t->running,tid);
        else thrd_yield();
    }
    if(res)*res=t->result;
    __rcc_reap(t);
    return thrd_success;
}
/*@*/
int tss_create(tss_t *key,tss_dtor_t dtor){
    unsigned i;
    __rcc_lock(&__keys_lock);
    for(i=0;i<__nkeys&&__keys[i].token;i++){}
    if(i==__nkeys){
        unsigned next=i?i*2:8;
        struct __key *more=next>i?realloc(__keys,(size_t)next*sizeof *__keys):0;
        if(!more){__keys_lock=0;return thrd_error;}
        __rcc_bytes_fill(more+i,0,(next-i)*sizeof *__keys);
        __keys=more;__nkeys=next;
    }
    __keys[i].dtor=dtor;
    *key=__keys[i].token=(++__generation<<32)|i;
    __keys_lock=0;
    return thrd_success;
}
/*@*/
void tss_delete(tss_t key){
    unsigned i=key;
    __rcc_lock(&__keys_lock);
    if(i<__nkeys&&__keys[i].token==key)__keys[i].token=0;
    __keys_lock=0;
}
/*@*/
int __rcc_active_key(tss_t key,tss_dtor_t *dtor){
    unsigned i=key;
    int ok;
    __rcc_lock(&__keys_lock);
    ok=key&&i<__nkeys&&__keys[i].token==key;
    if(ok&&dtor)*dtor=__keys[i].dtor;
    __keys_lock=0;
    return ok;
}
/*@*/
int tss_set(tss_t key,void *v){
    struct __thread *t=__rcc_self();
    unsigned i=key;
    if(!__rcc_active_key(key,0))return thrd_error;
    if(i>=t->count){
        size_t next=t->count?2*t->count:8;
        struct __value *more;
        if(next<=i)next=(size_t)i+1;
        more=realloc(t->values,next*sizeof *more);
        if(!more)return thrd_error;
        __rcc_bytes_fill(more+t->count,0,(next-t->count)*sizeof *more);
        t->values=more;t->count=next;
    }
    t->values[i].key=key;t->values[i].ptr=v;
    return thrd_success;
}
/*@*/
void *tss_get(tss_t key){
    struct __thread *t=__rcc_self();
    unsigned i=key;
    return i<t->count&&t->values[i].key==key&&__rcc_active_key(key,0)?t->values[i].ptr:0;
}
/*@*/
[[noreturn]] void thrd_exit(int res){
    size_t i;
    int pass,any;
    struct __thread *t=__rcc_self();
    for(pass=0;pass<4;pass++){
        any=0;
        for(i=0;i<t->count;i++){
            void *v=t->values[i].ptr;
            tss_dtor_t dtor;
            if(v&&__rcc_active_key(t->values[i].key,&dtor)&&dtor){
                t->values[i].ptr=0;dtor(v);any=1;
            }
        }
        if(!any)break;
    }
    t->result=res;
    if(--__live==0)exit(0);
    if(__rcc_parallel()){
        if(t==&__primary||__rcc_parallel()==2)t->running=0;
        __rcc_thread_exit();
    }
    t->running=0;
    for(;;)thrd_yield();
}
/*@*/
int __rcc_expired(const struct timespec *ts){
    struct timespec now;
    if(!ts)return 0;
    if(timespec_get(&now,1)!=1)return 1;
    return now.tv_sec>ts->tv_sec||(now.tv_sec==ts->tv_sec&&now.tv_nsec>=ts->tv_nsec);
}
/*@*/
int thrd_sleep(const struct timespec *duration,struct timespec *remaining){
    struct timespec end;
    long r;
    if(!duration||duration->tv_sec<0||duration->tv_nsec<0||duration->tv_nsec>=1000000000)return -2;
    if(__rcc_parallel()){
        r=__rcc_sleep(duration,remaining);
        return r==0?0:r==-4?-1:-2;
    }
    if(!timespec_get(&end,1))return -2;
    if(duration->tv_sec>9223372036854775806L-end.tv_sec)return -2;
    end.tv_sec+=duration->tv_sec;end.tv_nsec+=duration->tv_nsec;
    if(end.tv_nsec>=1000000000){end.tv_sec++;end.tv_nsec-=1000000000;}
    while(!__rcc_expired(&end))thrd_yield();
    return 0;
}
/*@*/
void call_once(once_flag *flag,__callback cb){
    int expected=0;
    if(__rcc_atomic_compare(&flag->state,&expected,1)){cb();flag->state=2;}
    else while(flag->state!=2)thrd_yield();
}
/*@*/
int mtx_init(mtx_t *m,int type){
    if(type&~3)return thrd_error;
    m->type=type;m->depth=0;m->owner=0;
    return thrd_success;
}
/*@*/
void mtx_destroy(mtx_t *m){m->owner=0;}
/*@*/
int mtx_trylock(mtx_t *m){
    thrd_t id=thrd_current(),free_id=0;
    if(__rcc_atomic_compare(&m->owner,&free_id,id))m->depth=1;
    else if(free_id==id&&(m->type&mtx_recursive)){
        if(m->depth==~0U)return thrd_error;
        m->depth++;
    }else return thrd_busy;
    return thrd_success;
}
/*@*/
int mtx_lock(mtx_t *m){
    int r;
    while((r=mtx_trylock(m))==thrd_busy)thrd_yield();
    return r;
}
/*@*/
int mtx_timedlock(mtx_t *m,const struct timespec *ts){
    int r;
    while((r=mtx_trylock(m))==thrd_busy){
        if(__rcc_expired(ts))return thrd_timedout;
        thrd_yield();
    }
    return r;
}
/*@*/
int mtx_unlock(mtx_t *m){
    if(m->owner!=thrd_current())return thrd_error;
    if(!--m->depth)m->owner=0;
    return thrd_success;
}
/*@*/
int cnd_init(cnd_t *c){c->lock=0;c->first=c->last=0;return thrd_success;}
/*@*/
void cnd_destroy(cnd_t *c){c->first=c->last=0;}
/*@*/
int __rcc_notify(cnd_t *c,int all){
    __rcc_lock(&c->lock);
    while(c->first){
        struct __waiter *w=c->first;
        c->first=w->next;
        if(!c->first)c->last=0;
        w->waiting=0;
        if(!all)break;
    }
    c->lock=0;
    return thrd_success;
}
/*@*/
int cnd_broadcast(cnd_t *c){return __rcc_notify(c,1);}
/*@*/
int cnd_signal(cnd_t *c){return __rcc_notify(c,0);}
/*@*/
int cnd_timedwait(cnd_t *c,mtx_t *m,const struct timespec *ts){
    struct __waiter w={0,1};
    int r=thrd_success;
    __rcc_lock(&c->lock);
    if(mtx_unlock(m)!=thrd_success){c->lock=0;return thrd_error;}
    if(c->last)c->last->next=&w;else c->first=&w;
    c->last=&w;c->lock=0;
    while(w.waiting){
        if(__rcc_expired(ts)){
            __rcc_lock(&c->lock);
            if(w.waiting){
                struct __waiter *p=c->first,*prev=0;
                while(p!=&w){prev=p;p=p->next;}
                if(prev)prev->next=w.next;else c->first=w.next;
                if(c->last==&w)c->last=prev;
                r=thrd_timedout;
            }
            c->lock=0;
            break;
        }
        thrd_yield();
    }
    return mtx_lock(m)==thrd_success?r:thrd_error;
}
/*@*/
int cnd_wait(cnd_t *c,mtx_t *m){return cnd_timedwait(c,m,0);}

/*@*/
double creal(double _Complex z){return __rcc_real(z);}
/*@*/
double cimag(double _Complex z){return __rcc_imag(z);}
/*@*/
double _Complex conj(double _Complex z){return __rcc_cmplx(creal(z),-cimag(z));}
/*@*/
double _Complex cproj(double _Complex z){
    if(fabs(creal(z))==__rcc_inf||fabs(cimag(z))==__rcc_inf)
        return __rcc_cmplx(__rcc_inf,copysign(0.0,cimag(z)));
    return z;
}
/*@*/
double cabs(double _Complex z){return hypot(creal(z),cimag(z));}
/*@*/
double carg(double _Complex z){return atan2(cimag(z),creal(z));}
/*@*/
double __rcc_unit(double x){return copysign(fabs(x)==__rcc_inf?1.0:0.0,x);}
/*@*/
double __rcc_cdot(double a,double b,double c,double d){
    int i,j,k,h;
    double p,q;
    if(!a||!b||!c||!d)return a*b+c*d;
    p=frexp(a,&i)*frexp(b,&j);q=frexp(c,&k)*frexp(d,&h);
    i+=j;k+=h;
    if(i>=k)return ldexp(p+(k<i-64?0:ldexp(q,k-i)),i);
    return ldexp(q+(i<k-64?0:ldexp(p,i-k)),k);
}
/*@*/
double _Complex __rcc_cprod(double a,double b,double c,double d){
    double x,y,r=fmax(fabs(a),fabs(b)),s=fmax(fabs(c),fabs(d));
    if(r>=0x1p-500&&r<0x1p500&&s>=0x1p-500&&s<0x1p500)return __rcc_cmplx(a*c-b*d,a*d+b*c);
    if(r==__rcc_inf||s==__rcc_inf){
        if(r==__rcc_inf){a=__rcc_unit(a);b=__rcc_unit(b);}
        if(s==__rcc_inf){c=__rcc_unit(c);d=__rcc_unit(d);}
        if(a!=a)a=copysign(0.0,a);if(b!=b)b=copysign(0.0,b);
        if(c!=c)c=copysign(0.0,c);if(d!=d)d=copysign(0.0,d);
        return __rcc_cmplx(__rcc_inf*(a*c-b*d),__rcc_inf*(a*d+b*c));
    }
    x=__rcc_cdot(a,c,-b,d);y=__rcc_cdot(a,d,b,c);
    return __rcc_cmplx(x,y);
}
/*@*/
double _Complex __rcc_cquot(double a,double b,double c,double d){
    double x,y,r=fmax(fabs(a),fabs(b)),s=fmax(fabs(c),fabs(d)),q;
    int i=0,j=0;
    if(!c&&!d){
        q=copysign(__rcc_inf,c);return __rcc_cmplx(q*a,q*b);
    }
    if(r==__rcc_inf&&s<__rcc_inf){
        a=__rcc_unit(a);b=__rcc_unit(b);
        return __rcc_cmplx(__rcc_inf*(a*c+b*d),__rcc_inf*(b*c-a*d));
    }
    if(s==__rcc_inf&&r<__rcc_inf){
        c=__rcc_unit(c);d=__rcc_unit(d);
        return __rcc_cmplx(0.0*(a*c+b*d),0.0*(b*c-a*d));
    }
    if(r==__rcc_inf&&s==__rcc_inf)return __rcc_cmplx(__rcc_nan,__rcc_nan);
    if(r<0x1p-500||r>=0x1p500||s<0x1p-500||s>=0x1p500){
        frexp(r,&i);frexp(s,&j);
        a=ldexp(a,-i);b=ldexp(b,-i);c=ldexp(c,-j);d=ldexp(d,-j);
    }
    if(fabs(c)>=fabs(d)){
        s=d/c;q=c+s*d;
        x=(a+b*s)/q;y=(b-a*s)/q;
    }else{
        s=c/d;q=d+s*c;
        x=(a*s+b)/q;y=(b*s-a)/q;
    }
    if(i!=j){x=ldexp(x,i-j);y=ldexp(y,i-j);}
    return __rcc_cmplx(x,y);
}
/*@*/
double __rcc_log_abs(double x,double y){
    double a=fabs(x),b=fabs(y),t;
    if(a==__rcc_inf||b==__rcc_inf)return __rcc_inf;
    if(a<b){t=a;a=b;b=t;}
    if(a==0)return b==0?log(0.0):b;
    if(a>0.75&&a<1.25)return 0.5*log1p((a-1)*(a+1)+b*b);
    t=b/a;return log(a)+0.5*log1p(t*t);
}
/*@*/
double _Complex clog(double _Complex z){return __rcc_cmplx(__rcc_log_abs(creal(z),cimag(z)),carg(z));}
/*@*/
double _Complex csqrt(double _Complex z){
    double x=creal(z),y=cimag(z),u=fabs(x),v=fabs(y),t;
    int i;
    if(v==__rcc_inf)return __rcc_cmplx(__rcc_inf,y);
    if(u==__rcc_inf){
        if(x<0)return __rcc_cmplx(y!=y?y:0.0,copysign(u,y));
        return __rcc_cmplx(x,y!=y?y:copysign(0.0,y));
    }
    if(!v&&x==x){
        if(x<0)return __rcc_cmplx(0.0,copysign(sqrt(u),y));
        return __rcc_cmplx(sqrt(u),y);
    }
    frexp(fmax(u,v),&i);
    if(i%2)i--;
    u=ldexp(u,-i);v=ldexp(v,-i);
    t=ldexp(sqrt(0.5*(hypot(u,v)+u)),i/2);
    if(x<0)return __rcc_cmplx(fabs(y)/(2*t),copysign(t,y));
    return __rcc_cmplx(t,y/(2*t));
}
/*@*/
double __rcc_expmul(double x,double f){
    double t;
    if(f!=f||(!f&&x==x))return f;
    if(x<700)return f*exp(x);
    if(x>1455)return copysign(__rcc_inf,f);
    t=exp(x*0.25);
    return (((f*t)*t)*t)*t;
}
/*@*/
double _Complex cexp(double _Complex z){
    double x=creal(z),y=cimag(z);
    if(!y)return __rcc_cmplx(exp(x),y);
    if(fabs(y)==__rcc_inf||y!=y){
        if(x==-__rcc_inf)return __rcc_cmplx(0.0,copysign(0.0,y));
        return __rcc_cmplx(x==__rcc_inf?x:__rcc_nan,__rcc_nan);
    }
    return __rcc_cmplx(__rcc_expmul(x,cos(y)),__rcc_expmul(x,sin(y)));
}
/*@*/
double _Complex cpow(double _Complex z,double _Complex w){
    double x=creal(w),y=cimag(w),r=creal(z),s=cimag(z),a,b;
    double _Complex p,q;
    unsigned n;
    if(!x&&!y)return 1.0;
    if(!y&&!s&&r>=0)return __rcc_cmplx(pow(r,x),copysign(0.0,s*x));
    if(!y&&fabs(x)<2147483648.0&&x==(long)x){
        n=(unsigned)fabs(x);p=1.0;
        q=x<0?__rcc_cquot(1,0,r,s):z;
        while(n){
            if(n&1)p=__rcc_cprod(creal(p),cimag(p),creal(q),cimag(q));
            n>>=1;
            if(n)q=__rcc_cprod(creal(q),cimag(q),creal(q),cimag(q));
        }
        return p;
    }
    a=__rcc_log_abs(r,s);b=atan2(s,r);
    r=x*a-y*b;s=y*a+x*b;
    if(r!=r&&s!=s)return cexp(__rcc_cprod(x,y,a,b));
    return cexp(__rcc_cmplx(r,s));
}

/*@*/
double _Complex ccosh(double _Complex z){
    double x=creal(z),y=cimag(z),a=fabs(x);
    if(!y)return __rcc_cmplx(cosh(x),copysign(1.0,x)*y);
    if(fabs(y)==__rcc_inf||y!=y){
        if(fabs(y)==__rcc_inf)feraiseexcept(1);
        return __rcc_cmplx(a==__rcc_inf?a:__rcc_nan,!x?0.0:__rcc_nan);
    }
    if(!x)return __rcc_cmplx(cos(y),copysign(1.0,sin(y))*x);
    if(a>20)return __rcc_cmplx(__rcc_expmul(a,0.5*cos(y)),__rcc_expmul(a,copysign(0.5,x)*sin(y)));
    return __rcc_cmplx(cosh(x)*cos(y),sinh(x)*sin(y));
}
/*@*/
double _Complex csinh(double _Complex z){
    double x=creal(z),y=cimag(z),a=fabs(x);
    if(!y)return __rcc_cmplx(sinh(x),y);
    if(fabs(y)==__rcc_inf||y!=y){
        if(fabs(y)==__rcc_inf)feraiseexcept(1);
        return __rcc_cmplx(!x?x:a==__rcc_inf?a:__rcc_nan,__rcc_nan);
    }
    if(!x)return __rcc_cmplx(x*copysign(1.0,cos(y)),sin(y));
    if(a>20)return __rcc_cmplx(__rcc_expmul(a,copysign(0.5,x)*cos(y)),__rcc_expmul(a,0.5*sin(y)));
    return __rcc_cmplx(sinh(x)*cos(y),cosh(x)*sin(y));
}
/*@*/
double _Complex ctanh(double _Complex z){
    double x=creal(z),y=cimag(z),a=fabs(x),s,c,d;
    if(!y)return __rcc_cmplx(tanh(x),y);
    if(fabs(y)==__rcc_inf||y!=y){
        if(a==__rcc_inf)return __rcc_cmplx(copysign(1,x),copysign(0,y));
        if(fabs(y)==__rcc_inf)feraiseexcept(1);
        return __rcc_cmplx(!x?x:__rcc_nan,__rcc_nan);
    }
    if(!x)return __rcc_cmplx(x,tan(y));
    if(a>20)return __rcc_cmplx(copysign(1.0,x),2*exp(-2*a)*sin(2*y));
    s=sinh(x);c=cos(y);d=s*s+c*c;
    return __rcc_cmplx(s*cosh(x)/d,c*sin(y)/d);
}
/*@*/
double _Complex ccos(double _Complex z){return ccosh(__rcc_cmplx(-cimag(z),creal(z)));}
/*@*/
double _Complex csin(double _Complex z){
    double _Complex w=csinh(__rcc_cmplx(-cimag(z),creal(z)));
    return __rcc_cmplx(cimag(w),-creal(w));
}
/*@*/
double _Complex ctan(double _Complex z){
    double _Complex w=ctanh(__rcc_cmplx(-cimag(z),creal(z)));
    return __rcc_cmplx(cimag(w),-creal(w));
}
/*@*/
double _Complex __rcc_carcs(double x,double y,int cosine){
    double u=fabs(x),v=fabs(y),p,q,a,h,m,d,r,i;
    if(u==__rcc_inf||v==__rcc_inf||u>0x1p500||v>0x1p500){
        r=cosine?atan2(v,x):atan2(x,v);
        i=__rcc_log_abs(x,y)+0.6931471805599453;
    }else if(x!=x||y!=y){
        r=!x?(cosine?1.5707963267948966:x):__rcc_nan;
        i=__rcc_nan;
    }else{
        p=hypot(u+1,v);q=hypot(u-1,v);a=0.5*(p+q);
        d=v?v*0.5*(v/(p+(u+1))+v/(q+fabs(u-1))):0;
        m=(u>1?u-1:0)+d;
        h=sqrt((u<1?1-u:0)+d)*sqrt(a+u);
        if(v<0x1p-500&&u>1)h=v*(u/sqrt((u-1)*(u+1)));
        r=cosine?atan2(h,x):atan2(x,h);
        if(v<0x1p-500&&u<1)i=v/sqrt((1-u)*(1+u));
        else if(v<0x1p-500&&u==1){
            i=sqrt(v);
            r=cosine?atan2(i,x):atan2(x,i);
        }else i=log1p(m+sqrt(m*(m+2)));
    }
    return __rcc_cmplx(r,copysign(i,cosine?-y:y));
}
/*@*/
double _Complex casin(double _Complex z){return __rcc_carcs(creal(z),cimag(z),0);}
/*@*/
double _Complex cacos(double _Complex z){return __rcc_carcs(creal(z),cimag(z),1);}
/*@*/
double _Complex casinh(double _Complex z){
    double _Complex w=casin(__rcc_cmplx(-cimag(z),creal(z)));
    return __rcc_cmplx(cimag(w),-creal(w));
}
/*@*/
double _Complex cacosh(double _Complex z){
    double _Complex w=cacos(z);
    return __rcc_cmplx(fabs(cimag(w)),copysign(creal(w),cimag(z)));
}
/*@*/
double _Complex catanh(double _Complex z){
    double x=creal(z),y=cimag(z),u=fabs(x),v=fabs(y),a,b,r,i;
    if(u==__rcc_inf||v==__rcc_inf){
        r=0.0;i=y!=y?y:1.5707963267948966;
    }else if(x!=x||y!=y){
        return __rcc_cmplx(!x?x:__rcc_nan,__rcc_nan);
    }else if(u>0x1p500||v>0x1p500){
        if(u>=v){a=v/u;r=(1/u)/(1+a*a);}
        else{a=u/v;r=(a/v)/(1+a*a);}
        i=1.5707963267948966;
    }else{
        a=1-u;b=1+u;
        if(u==1&&v<0x1p-500)r=0.5*(0.6931471805599453-log(v));
        else r=!u?0:0.25*log1p(4*u/(a*a+v*v));
        i=0.5*atan2(2*v,a*b-v*v);
    }
    return __rcc_cmplx(copysign(r,x),copysign(i,y));
}
/*@*/
double _Complex catan(double _Complex z){
    double _Complex w=catanh(__rcc_cmplx(-cimag(z),creal(z)));
    return __rcc_cmplx(cimag(w),-creal(w));
}
