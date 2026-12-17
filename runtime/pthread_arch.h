/* RustLinux processes have a single thread and no FS-based TLS. */
extern struct __pthread __rcc_thread;
static inline uintptr_t __get_tp(void) { return (uintptr_t)&__rcc_thread; }
#define MC_PC gregs[REG_RIP]
