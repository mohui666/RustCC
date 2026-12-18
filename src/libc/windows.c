/* Native Windows kernel bindings used by the PE linker. The compiler builds
   the reachable routines with the same parser and optimizer as user code. */
typedef unsigned short W;
typedef unsigned long U;
typedef unsigned DWORD;
void *VirtualAlloc(void *,U,DWORD,DWORD);
int VirtualFree(void *,U,DWORD);
void ExitProcess(int);
void ExitThread(int);
long GetStdHandle(int);
int GetConsoleMode(long,unsigned *);
int ReadFile(long,void *,unsigned,unsigned *,void *);
int WriteFile(long,const void *,unsigned,unsigned *,void *);
long CreateFileW(const W *,unsigned,unsigned,void *,unsigned,unsigned,void *);
int CloseHandle(long);
int SetFilePointerEx(long,long,long *,int);
int DeleteFileW(const W *);
int MoveFileExW(const W *,const W *,unsigned);
int MultiByteToWideChar(unsigned,unsigned,const char *,int,W *,int);
int WideCharToMultiByte(unsigned,unsigned,const W *,int,char *,int,void *,void *);
W *GetCommandLineW(void);
W *GetEnvironmentStringsW(void);
int FreeEnvironmentStringsW(W *);
unsigned GetSystemDirectoryW(W *,unsigned);
int CreateProcessW(W *,W *,void *,void *,int,int,void *,void *,void *,void *);
unsigned WaitForSingleObject(long,unsigned);
int GetExitCodeProcess(long,DWORD *);
unsigned GetLastError(void);
void GetSystemTimePreciseAsFileTime(U *);
int GetProcessTimes(long,U *,U *,U *,U *);
long CreateWaitableTimerW(void *,int,void *);
int SetWaitableTimer(long,long *,int,void *,void *,int);
int SwitchToThread(void);
long CreateThread(void *,U,void *,void *,unsigned,unsigned *);
int __entry(void *);

void *win_map(U n){return VirtualAlloc(0,n,0x3000,4);}
long win_unmap(void *p,U n){return VirtualFree(p,0,0x8000)?0:-1;}
void win_free(void *p){if(p)VirtualFree(p,0,0x8000);}
W *win_wide(const char *s){
    int n=MultiByteToWideChar(65001,8,s,-1,0,0);
    W *result;
    if(n<=0)return 0;
    result=win_map((U)n*2);
    if(result&&!MultiByteToWideChar(65001,8,s,-1,result,n)){win_free(result);return 0;}
    return result;
}
char *win_narrow(const W *s){
    int n=WideCharToMultiByte(65001,0,s,-1,0,0,0,0);
    char *result;
    if(n<=0)return 0;
    result=win_map(n);
    if(result&&!WideCharToMultiByte(65001,0,s,-1,result,n,0,0)){win_free(result);return 0;}
    return result;
}

struct Startup { long count; char **args,**env; };
char **win_env(void){
    W *block=GetEnvironmentStringsW(),*p=block;
    U n=0;
    char **env,*data;
    if(!p)return 0;
    while(*p){++n;while(*p)++p;++p;}
    env=win_map((n+1)*8+(U)(p-block+1)*3);
    if(!env){FreeEnvironmentStringsW(block);return 0;}
    data=(char *)(env+n+1);p=block;n=0;
    while(*p){
        W *start=p;
        while(*p)++p;
        ++p;
        env[n++]=data;
        data+=WideCharToMultiByte(65001,0,start,p-start,data,(p-start)*3,0,0);
    }
    env[n]=0;
    FreeEnvironmentStringsW(block);
    return env;
}
struct Startup *win_args(void){
    char *p=win_narrow(GetCommandLineW()),*dst=p;
    U len=0;
    struct Startup *result;
    if(!p)ExitProcess(127);
    while(p[len])++len;
    result=win_map(sizeof(*result)+8*(len+2));
    if(!result)ExitProcess(127);
    result->args=(char **)(result+1);
    while(*p){
        int quoted=0;
        while(*p==' '||*p=='\t')++p;
        if(!*p)break;
        result->args[result->count++]=dst;
        while(*p){
            unsigned slashes=0;
            if(!quoted&&(*p==' '||*p=='\t'))break;
            while(*p=='\\'){++slashes;++p;}
            if(*p=='"'){
                for(unsigned i=0;i<slashes/2;++i)*dst++='\\';
                if(slashes&1)*dst++='"';
                else if(quoted&&p[1]=='"'){*dst++='"';++p;}
                else quoted=!quoted;
                ++p;
            }else{
                while(slashes){*dst++='\\';--slashes;}
                if(!*p||(!quoted&&(*p==' '||*p=='\t')))break;
                *dst++=*p++;
            }
        }
        while(*p==' '||*p=='\t')++p;
        *dst++=0;
    }
    result->args[result->count]=0;
    result->env=win_env();
    return result;
}
long win_handle(int fd){
    return (unsigned)fd<=2?GetStdHandle(-10-fd):fd;
}
long win_terminal(int fd,void *scratch){
    return GetConsoleMode(win_handle(fd),scratch)?0:-1;
}
long win_read(int fd,void *p,U n){
    unsigned count=0;
    if(n>0xffffffffUL)n=0xffffffffUL;
    if(!ReadFile(win_handle(fd),p,n,&count,0))return GetLastError()==109?0:-1;
    return count;
}
long win_write(int fd,const void *p,U n){
    unsigned count=0;
    if(n>0xffffffffUL)n=0xffffffffUL;
    if(!WriteFile(win_handle(fd),p,n,&count,0))return -1;
    return count;
}
long win_open(const char *name,int flags,int mode){
    W *path=win_wide(name);
    unsigned access=(flags&3)==1?0:0x80000000U;
    unsigned create=(flags&128)?1:(flags&512)?2:(flags&64)?4:3;
    long handle;
    if(!path)return -22;
    if(flags&3)access|=flags&1024?4:0x40000000U;
    handle=CreateFileW(path,access,7,0,create,128,0);
    unsigned err=GetLastError();
    win_free(path);
    return handle!=-1?handle:err==80||err==183?-17:err==5?-13:-2;
}
long win_close(int fd){return CloseHandle(win_handle(fd))?0:-1;}
long win_seek(int fd,long pos,int origin){
    long result;
    return SetFilePointerEx(win_handle(fd),pos,&result,origin)?result:-1;
}
long win_delete(const char *name){
    W *path=win_wide(name);
    int result=path&&DeleteFileW(path);
    win_free(path);
    return result?0:-1;
}
long win_rename(const char *name,const char *newname){
    W *a=win_wide(name),*b=win_wide(newname);
    int result=a&&b&&MoveFileExW(a,b,1);
    win_free(a);win_free(b);
    return result?0:-1;
}
long win_clock(void){
    U create,exit,kernel,user;
    if(!GetProcessTimes(-1,&create,&exit,&kernel,&user))return -1;
    return (user+kernel)/10;
}
long win_time(void){
    U ticks;
    GetSystemTimePreciseAsFileTime(&ticks);
    return ticks/10000000-11644473600UL;
}
long win_now(long *p){
    U ticks;
    GetSystemTimePreciseAsFileTime(&ticks);
    p[0]=ticks/10000000-11644473600UL;
    p[1]=ticks%10000000*100;
    return 0;
}
long win_res(long *p){p[0]=0;p[1]=100;return 0;}
long win_sleep(const long *duration,long *remaining){
    long ticks,timer;
    int ok;
    if(duration[0]>922337203684L)return -1;
    ticks=-(duration[0]*10000000+(duration[1]+99)/100);
    if(!ticks)return 0;
    timer=CreateWaitableTimerW(0,0,0);
    if(!timer)return -1;
    ok=SetWaitableTimer(timer,&ticks,0,0,0,0)&&WaitForSingleObject(timer,-1)==0;
    CloseHandle(timer);
    return ok?0:-1;
}
long win_spawn(long fn,long id,long *context,int *running){
    long handle;
    context[0]=id;context[1]=__argc();context[2]=__argv();context[3]=__env();context[4]=fn;
    handle=CreateThread(0,0,(void *)__entry,context,0,0);
    if(!handle)return -1;
    CloseHandle(handle);
    return 0;
}
long win_yield(void){SwitchToThread();return 0;}
void win_thread_exit(void){ExitThread(0);}
long win_shell(const char *s){
    W path[32768],*cmd;
    unsigned n=GetSystemDirectoryW(path,32768);
    const char *suffix="\\cmd.exe";
    const char *options=" /D /S /C \"";
    U startup[13]={},proc[3]={};
    DWORD code=1;
    unsigned len=0,k=0;
    if(!s)return n>0;
    if(!n||n>32750)return -1;
    while(*suffix)path[n++]=*suffix++;
    path[n]=0;
    len=MultiByteToWideChar(65001,8,s,-1,0,0);
    if(!len||len+n+20>32767)return -1;
    cmd=win_map(2UL*(len+n+20));
    if(!cmd)return -1;
    cmd[k++]='"';for(unsigned i=0;i<n;++i)cmd[k++]=path[i];cmd[k++]='"';
    while(*options)cmd[k++]=*options++;
    MultiByteToWideChar(65001,8,s,-1,cmd+k,len);
    cmd[k+len-1]='"';cmd[k+len]=0;
    startup[0]=104;
    int ok=CreateProcessW(path,cmd,0,0,1,0,0,0,startup,proc);
    win_free(cmd);
    if(!ok)return -1;
    if(WaitForSingleObject(proc[0],-1)==0)GetExitCodeProcess(proc[0],&code);
    CloseHandle(proc[0]);CloseHandle(proc[1]);
    return code;
}
