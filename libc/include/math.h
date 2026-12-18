#define HUGE_VAL (1.0/0.0)
#if __STDC_VERSION__ >= 199901L
#define INFINITY ((float)HUGE_VAL)
#define NAN ((float)(0.0/0.0))
#endif
