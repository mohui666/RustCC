/* Single-threaded musl port for the native RustLinux 0.12 ABI. */
#include "pthread_impl.h"
#include "ksigaction.h"
#include <sys/uio.h>
#include <sys/mman.h>
#include <fcntl.h>
#include <unistd.h>
#include <string.h>
#include <time.h>

struct pthread __rcc_thread;
static size_t auxv[2];
extern char **__environ;
extern int main(int, char **);

static long trap(long n, long a, long b, long c)
{
    __asm__ volatile("int $0x80" : "+a"(n) : "D"(a), "S"(b), "d"(c) : "memory","cc");
    return n;
}

_Noreturn void _start(int argc, char **argv, char **envp)
{
    __environ = envp;
    libc.page_size = 4096;
    libc.auxv = auxv;
    __rcc_thread.self = __rcc_thread.next = __rcc_thread.prev = &__rcc_thread;
    __rcc_thread.tid = trap(20,0,0,0);
    __rcc_thread.locale = &libc.global_locale;
    exit(main(argc,argv));
}

/* Let mallocng obtain metadata and data from a common anonymous page pool.
   Only the kernel brk grows. Released pages are reusable within this process. */
static long pool;
static unsigned char used[448];
static long pages(long addr, unsigned long bytes, long flags, int release)
{
    if (!bytes || bytes > sizeof used * 4096) return -ENOMEM;
    if (!pool) pool = (trap(45,0,0,0) + 4095) & -4096L;
    size_t n = (bytes + 4095) / 4096;
    if (release) {
        if (addr < pool || addr % 4096) return -EINVAL;
        size_t i = (addr - pool)/4096;
        if (i+n > sizeof used) return -EINVAL;
        memset(used+i,0,n);
        return 0;
    }
    if (!(flags & MAP_ANONYMOUS) || (flags & MAP_FIXED)) return -ENOSYS;
    for (size_t i=0, run=0; i<sizeof used; ++i) {
        run = used[i] ? 0 : run+1;
        if (run != n) continue;
        long end = pool + (i+1)*4096;
        if (end > trap(45,0,0,0) && trap(45,end,0,0) != end) return -ENOMEM;
        memset(used+i+1-n,1,n);
        long start = end - n*4096;
        memset((void *)start,0,n*4096);
        return start;
    }
    return -ENOMEM;
}

/* The guest shell accepts sh -c, but has no posix_spawn or clone. */
int system(const char *command)
{
    if (!command) return 1;
    long child = trap(2,0,0,0);
    if (child < 0) return -1;
    if (!child) {
        const char *args[] = {"sh", "-c", command, NULL};
        trap(11,(long)"/bin/sh",(long)args,(long)__environ);
        _Exit(127);
    }
    int status;
    long result;
    do result = trap(7,child,(long)&status,0); while (result == -EINTR);
    return result < 0 ? -1 : status;
}

static long vector_io(long op, long fd, struct iovec *v, int count)
{
    long total = 0;
    for (int i=0; i<count; ++i) {
        if (!v[i].iov_len) continue;
        long len = v[i].iov_len > 4096 ? 4096 : v[i].iov_len;
        long done = trap(op, fd, (long)v[i].iov_base, len);
        if (done < 0) return total ? total : done;
        total += done;
        if (op == 3 || (size_t)done != v[i].iov_len) break;
    }
    return total;
}

static void restore(void) { trap(106,0,0,0); }
static long action(long sig, struct k_sigaction *set, struct k_sigaction *get)
{
    struct native { void (*handler)(int); unsigned mask, flags; void (*restorer)(void); };
    struct native in, out;
    if (set) in = (struct native){set->handler, set->mask[0], 0, restore};
    long r = trap(67,sig,set ? (long)&in : 0,get ? (long)&out : 0);
    if (!r && get) {
        memset(get,0,sizeof *get);
        get->handler = out.handler;
        get->mask[0] = out.mask;
    }
    return r;
}

long __rcc_call(long nr,long a,long b,long c,long d,long e,long f)
{
    switch (nr) {
    case SYS_read: return trap(3,a,b,c>4096?4096:c);
    case SYS_write: return trap(4,a,b,c>4096?4096:c);
    case SYS_readv: return vector_io(3,a,(void *)b,c);
    case SYS_writev: return vector_io(4,a,(void *)b,c);
    case SYS_open: return trap(5,a,b,c);
    case SYS_close: return trap(6,a,0,0);
    case SYS_lseek: return trap(19,a,b,c);
    case SYS_unlink: return trap(10,a,0,0);
    case SYS_rmdir: return trap(40,a,0,0);
    case SYS_rename: return trap(38,a,b,0);
    case SYS_dup2: return trap(63,a,b,0);
    case SYS_fcntl: return trap(55,a,b,c);
    case SYS_exit_group: case SYS_exit: return trap(1,a,0,0);
    case SYS_brk: return 0; /* select mallocng's mmap path */
    case SYS_mmap: return pages(a,b,d,0);
    case SYS_munmap: return pages(a,b,0,1);
    case SYS_mprotect: return -ENOSYS;
    case SYS_gettid: case SYS_getpid: return trap(20,0,0,0);
    case SYS_kill: case SYS_tkill: return trap(37,a,b,0);
    case SYS_rt_sigaction: return action(a,(void *)b,(void *)c);
    case SYS_rt_sigprocmask: {
        unsigned mask = trap(68,0,0,0);
        unsigned change = b ? *(unsigned *)b : 0;
        if (c) *(unsigned long *)c = mask;
        if (b) trap(69,a==SIG_BLOCK ? mask|change : a==SIG_UNBLOCK ? mask&~change : change,0,0);
        return 0;
    }
    case SYS_clock_gettime: {
        unsigned t[4];
        struct timespec *ts = (void *)b;
        if (a == CLOCK_PROCESS_CPUTIME_ID) {
            trap(43,(long)t,0,0);
            unsigned ticks = t[0]+t[1];
            ts->tv_sec = ticks/100;
            ts->tv_nsec = ticks%100*10000000;
        } else {
            trap(78,(long)t,0,0);
            ts->tv_sec = t[0];
            ts->tv_nsec = t[1]*1000;
        }
        return 0;
    }
    default: return -ENOSYS;
    }
}
