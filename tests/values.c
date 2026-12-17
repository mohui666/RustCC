#include <stdio.h>
#include <time.h>
#include <limits.h>
#include <string.h>
#include <stdlib.h>
#define LINE __LINE__
#define FAIL(n) do { printf("failed at %d\n",n); return 1; } while (0)
#define CHECK(e) do { if (!(e)) FAIL(LINE); } while (0)
#define CALL FUNCTION
#define FUNCTION(x) ((x) * 7)

typedef struct { int pair[2]; int last; } row;
static row rows[] = { 1,2,3, 4,5,6 };
static int add(int x,int y){return x+y;}
static void first(void){puts("first");}
static void second(void){puts("second");}

int main(void){
    volatile unsigned long big=ULONG_MAX-4095UL;
    double d=big;
    char s[128];
    struct tm when;
    time_t t=-1;
    int a[1 ? 4 : 9];
    int line=LINE;
    CHECK(line==25);
    CHECK(CALL(6)==42 && add(19,23)==42);
    CHECK(sizeof(a)==4*sizeof(int));
    CHECK(sizeof(rows)==2*sizeof(row) && rows[1].last==6);
    CHECK((unsigned long)d==big);
    CHECK(!strcmp(ctime(&t),"Wed Dec 31 23:59:59 1969\n"));
    t=951782400L;
    when=*gmtime(&t);
    CHECK(strftime(s,sizeof(s),"%Y-%m-%d %j %a",&when)>0);
    CHECK(!strcmp(s,"2000-02-29 060 Tue"));
    when.tm_hour=24;
    CHECK(mktime(&when)==t+86400 && when.tm_mday==1);
    CHECK(clock()>=0);
    CHECK(atexit(first)==0 && atexit(second)==0);
    puts("values OK");
    return 0;
}
