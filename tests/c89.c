/* Exercise all 15 hosted headers and the ABI across real calls. */
#include <assert.h>
#include <ctype.h>
#include <errno.h>
#include <float.h>
#include <limits.h>
#include <locale.h>
#include <math.h>
#include <setjmp.h>
#include <signal.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#if !defined(__STDC__) || defined(__STDC_VERSION__)
#error unexpected language version
#endif
#define JOIN(a,b) a ## b
#define STRING(x) #x
#define CHECK(x) do { if (!(x)) { printf("failed %s\n", #x); return 1; } } while(0)
typedef struct { unsigned low:3; unsigned high:5; int data[2]; } Record;
union Value { long number; double value; };
enum Color { red, blue=3, green };
static volatile sig_atomic_t caught;
static jmp_buf jump;
static void handler(int n) { caught=n; }
static int compare(const void *a,const void *b) {
    const int *p=a, *q=b;
    return (*p>*q)-(*p<*q);
}
static int add(int n,...) {
    va_list ap;
    int sum=0;
    va_start(ap,n);
    while(n--) sum+=va_arg(ap,int);
    va_end(ap);
    return sum;
}
static Record update(Record a) {
    a.low+=1;
    a.data[1]+=a.high;
    return a;
}
static int kr(x,y)
int x;
int y;
{ return x+y; }

int main(void)
{
    Record item={2,15,{5,7}};
    union Value u;
    int (*fn)(const void *, const void *)=compare;
    int a[4]={3,2,9,1};
    int inline=3, restrict=7;
    int *p, n=0;
    char buf[64];
    FILE *fp;
    volatile double input=2.;
    enum Color shade=green;
    time_t now;
    assert(CHAR_BIT>=8);
    CHECK(DBL_DIG>=10 && offsetof(Record,data)>0);
    CHECK(setlocale(LC_ALL,"C")!=NULL);
    CHECK(isalpha('R') && toupper('a')=='A');
    CHECK(!strcmp(STRING(RustCC),"Rust" "CC"));
    CHECK(JOIN(k,r)(inline,restrict)==10);
    item=update(item);
    CHECK(item.low==3 && item.data[1]==22);
    switch(shade) {
        case green: n=5; break;
        default: goto bad;
    }
    qsort(a,4,sizeof *a,fn);
    CHECK(a[0]==1 && a[3]==9);
    CHECK(add(8,1,2,3,4,5,6,7,8)==36);
    p=calloc(4,sizeof *p);
    CHECK(p!=NULL && p[3]==0);
    memcpy(p,a,sizeof a);
    p=realloc(p,1024);
    CHECK(p!=NULL && p[2]==3);
    free(p);
    errno=0;
    u.value=sqrt(input);
    CHECK(fabs(u.value*u.value-2.0)<1e-10);
    CHECK(sprintf(buf,"%d:%.3f",n,u.value)>0);
    CHECK(!strcmp(buf,"5:1.414"));
    fp=tmpfile();
    CHECK(fp!=NULL);
    CHECK(fputs(buf,fp)>=0);
    rewind(fp);
    CHECK(fscanf(fp,"%d",&n)==1 && n==5);
    CHECK(!fclose(fp));
    now=time(NULL);
    CHECK(now!=(time_t)-1 && gmtime(&now)!=NULL);
    CHECK(signal(SIGINT,handler)!=SIG_ERR);
    CHECK(raise(SIGINT)==0 && caught==SIGINT);
    if (!setjmp(jump)) longjmp(jump,42);
    CHECK(system(NULL)!=0);
    CHECK(system("echo shell-ok")==0);
    puts("C89 runtime OK");
    return 0;
bad:
    return 1;
}
