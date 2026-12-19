// Two separate executables exchange records on the same host. Only the
// reference generator links to MPFR. All result evaluation is done by rcc.
#include <fenv.h>
#include <float.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#pragma STDC FENV_ACCESS ON
// Keep signed zero observable and compare NaNs by class.
typedef union {
    uint64_t u;
    double v;
} Value;
typedef union {
    uint32_t u;
    float v;
} Single;
typedef struct {
    int32_t id, mode;
    double a, b, want;
} Record;
_Static_assert(sizeof(Record) == 32, "incompatible record format");

#define FUNCTIONS(F)                                                                               \
    F(exp, mpfr_exp(w, x, rnd), (x))                                                               \
    F(exp2, mpfr_exp2(w, x, rnd), (x))                                                             \
    F(exp10, mpfr_exp10(w, x, rnd), (x))                                                           \
    F(expm1, mpfr_expm1(w, x, rnd), (x))                                                           \
    F(exp2m1, mpfr_exp2m1(w, x, rnd), (x))                                                         \
    F(exp10m1, mpfr_exp10m1(w, x, rnd), (x))                                                       \
    F(log, mpfr_log(w, x, rnd), (x))                                                               \
    F(log2, mpfr_log2(w, x, rnd), (x))                                                             \
    F(log10, mpfr_log10(w, x, rnd), (x))                                                           \
    F(log1p, mpfr_log1p(w, x, rnd), (x))                                                           \
    F(log2p1, mpfr_log2p1(w, x, rnd), (x))                                                         \
    F(log10p1, mpfr_log10p1(w, x, rnd), (x))                                                       \
    F(pow, mpfr_pow(w, x, y, rnd), (x, y))                                                         \
    F(pown, mpfr_pow_si(w, x, (long)z.b, rnd), (x, (long)y))                                       \
    F(compoundn, mpfr_compound_si(w, x, (long)z.b, rnd), (x, (long)y))                             \
    F(rootn, mpfr_rootn_si(w, x, (long)z.b, rnd), (x, (long)y))                                    \
    F(sqrt, mpfr_sqrt(w, x, rnd), (x))                                                             \
    F(rsqrt, mpfr_rec_sqrt(w, x, rnd), (x))                                                        \
    F(cbrt, mpfr_cbrt(w, x, rnd), (x))                                                             \
    F(hypot, mpfr_hypot(w, x, y, rnd), (x, y))                                                     \
    F(sin, mpfr_sin(w, x, rnd), (x))                                                               \
    F(cos, mpfr_cos(w, x, rnd), (x))                                                               \
    F(tan, mpfr_tan(w, x, rnd), (x))                                                               \
    F(sinpi, mpfr_sinpi(w, x, rnd), (x))                                                           \
    F(cospi, mpfr_cospi(w, x, rnd), (x))                                                           \
    F(tanpi, mpfr_tanpi(w, x, rnd), (x))                                                           \
    F(asin, mpfr_asin(w, x, rnd), (x))                                                             \
    F(acos, mpfr_acos(w, x, rnd), (x))                                                             \
    F(atan, mpfr_atan(w, x, rnd), (x))                                                             \
    F(atan2, mpfr_atan2(w, x, y, rnd), (x, y))                                                     \
    F(asinpi, mpfr_asinpi(w, x, rnd), (x))                                                         \
    F(acospi, mpfr_acospi(w, x, rnd), (x))                                                         \
    F(atanpi, mpfr_atanpi(w, x, rnd), (x))                                                         \
    F(atan2pi, mpfr_atan2pi(w, x, y, rnd), (x, y))                                                 \
    F(asinh, mpfr_asinh(w, x, rnd), (x))                                                           \
    F(acosh, mpfr_acosh(w, x, rnd), (x))                                                           \
    F(atanh, mpfr_atanh(w, x, rnd), (x))                                                           \
    F(sinh, mpfr_sinh(w, x, rnd), (x))                                                             \
    F(cosh, mpfr_cosh(w, x, rnd), (x))                                                             \
    F(tanh, mpfr_tanh(w, x, rnd), (x))                                                             \
    F(erf, mpfr_erf(w, x, rnd), (x))                                                               \
    F(erfc, mpfr_erfc(w, x, rnd), (x))                                                             \
    F(lgamma, mpfr_lgamma(w, &sign, x, rnd), (x))                                                  \
    F(tgamma, mpfr_gamma(w, x, rnd), (x))
#define ID(fn, ref, args) OP_##fn,
enum { FUNCTIONS(ID) OPS };

#ifdef REFERENCE
#include <mpfr.h>
static uint64_t state;
static uint64_t sample(void) {
    state = state * 6364136223846793005UL + 1442695040888963407UL;
    return state;
}
static double arbitrary(int single) {
    if (single) {
        Single w;
        do {
            w.u = (uint32_t)(sample() >> 32);
        } while (!isfinite(w.v));
        return w.v;
    }
    Value w;
    do {
        w.u = sample();
    } while (!isfinite(w.v));
    return w.v;
}
static double unit(void) { return (sample() >> 11) * 0x1p-52 - 1; }
static void inputs(int op, int i, int single, double *a, double *b) {
    int k = i % 8;
    double x = arbitrary(single), y = arbitrary(single), t = unit(), u = unit();
    if (k == 7)
        x = copysign((single ? FLT_TRUE_MIN : DBL_TRUE_MIN) * (double)(sample() & 4095), x);
    if (op < OP_log) {
        const double edge = single ? (op % 3 == 0   ? 89
                                      : op % 3 == 1 ? 128
                                                    : 38)
                                   : (op % 3 == 0   ? 710
                                      : op % 3 == 1 ? 1024
                                                    : 308);
        if (k < 3)
            x = t * (edge + (single ? 19 : 80));
        if (k == 3)
            x = t;
        if (k == 4)
            x = t * 0.003;
        if (k == 5)
            x = copysign(edge, t) + u;
    } else if (op < OP_pow) {
        if (k < 2)
            x = 1 + t * 0.004;
        if (k == 2)
            x = 1 + t;
        if (k == 3)
            x = 1 + t * (single ? 0x1p-15 : 0x1p-40);
        if (k == 4)
            x = 8 * t;
        if (op < OP_log1p)
            x = fabs(x);
        else if (k <= 3)
            x = x - 1;
        else if (x <= -1)
            x = fabs(x);
    } else if (op == OP_pow) {
        if (k == 0) {
            x = fabs(x);
            y = 1.5;
        }
        if (k == 1) {
            x = fabs(x);
            y = 2 * t;
        }
        if (k == 2) {
            x = t + 1;
            y = 1000 * u;
        }
        if (k == 3) {
            x = t + 1;
            y = 10 * u;
        }
        if (k == 4) {
            x = t * (single ? 0x1p-15 : 0x1p-40) + 1;
            y = u * (single ? 0x1p24 : 0x1p49);
        }
        if (k == 5) {
            x = t * (single ? 0x1p-21 : 0x1p-50) + 1;
            y = u * (single ? 0x1p30 : 0x1p59);
        }
        if (k == 6) {
            x = t * 4;
            y = (int)(u * 48);
        }
        if (k == 7) {
            x = fabs(x);
            y *= 0.5;
        }
    } else if (op <= OP_rootn) {
        if (k < 2)
            x = t * 2;
        if (k == 2)
            x = t * 0x1p-43;
        if (k == 3)
            x = 1 + t * (single ? 0x1p-15 : 0x1p-32);
        y = (int)(u * 200);
        if (!y)
            y = 1;
        if (k == 4)
            y = (long)(u * 0x1p62);
        if (op == OP_compoundn && x < -1)
            x = fabs(x);
    } else if (op <= OP_hypot) {
        if (op < OP_cbrt)
            x = fabs(x);
        if (k <= 2) {
            x = fabs(8 * t);
            y = 8 * u;
        }
        if (k == 3)
            y = x * (1 + u);
        if (!isfinite(y) || (single && fabs(y) > FLT_MAX))
            y = 0;
    } else if (op <= OP_tanpi) {
        if (k == 0)
            x = t;
        if (k == 1)
            x = t * 16;
        if (k == 2)
            x = t * 1e6;
        if (k == 3)
            x = ldexp(t, 100);
        if (k == 4)
            x = (long)(t * (single ? 0x1p13 : 0x1p40)) + u * .5;
    } else if (op <= OP_atanh) {
        if (k < 4) {
            x = t;
            y = u;
        }
        if (k == 4)
            x = t * 8;
        if (op == OP_asin || op == OP_acos || op == OP_asinpi || op == OP_acospi ||
            op == OP_atanh) {
            if (k == 4 || k == 5)
                x = copysign(1 - fabs(u) * (single ? 0x1p-19 : 0x1p-43), t);
            if (fabs(x) > 1)
                x = t;
        }
        if (op == OP_acosh)
            x = k == 3 ? 1 + fabs(t) * 1e-7 : 1 + fabs(x);
    } else if (op <= OP_erfc) {
        if (k == 0)
            x = t * 0.001;
        if (k == 1)
            x = t;
        if (k == 2)
            x = t * 30;
        if (k == 3)
            x = t * 4;
        if (k == 4)
            x = t * (single ? 90 : 710);
        if (k == 5)
            x = t * 9;
    } else {
        if (k < 4)
            x = (single ? 43 : 190) * t;
        if (k == 4)
            x = t * 4;
        if (k == 5)
            x = (int)(t * 64) + u * (single ? 0x1p-12 : 0x1p-32);
        if (k == 6)
            x = t * (single ? 1e-6 : 1e-12);
    }
    *a = single ? (float)x : x;
    *b = (single && (op < OP_pown || op > OP_rootn)) ? (float)y : y;
}
#define ORACLE(fn, ref, args)                                                                      \
    case OP_##fn:                                                                                  \
        ref;                                                                                       \
        break;
int main(int argc, char **argv) {
    if (argc != 2)
        return 2;
    int count = atoi(argv[1]), sign;
    if (count < 1 || count > 1000000)
        return 2;
    mpfr_t x, y, w;
    mpfr_inits2(256, x, y, w, (mpfr_ptr)0);
    const mpfr_rnd_t modes[] = {MPFR_RNDN, MPFR_RNDD, MPFR_RNDU, MPFR_RNDZ};
    fprintf(stderr, "MPFR %s, %d functions, %d inputs per precision\n", mpfr_get_version(), OPS,
            count);
    for (int id = 0; id < 2 * OPS; id++) {
        int op = id % OPS, single = id >= OPS;
        state = 45899233 + id * 61;
        for (int i = 0; i < count; i++) {
            Record z = {.id = id};
            inputs(op, i, single, &z.a, &z.b);
            mpfr_set_d(x, z.a, MPFR_RNDN);
            mpfr_set_d(y, z.b, MPFR_RNDN);
            for (z.mode = 0; z.mode < 4; z.mode++) {
                mpfr_rnd_t rnd = modes[z.mode];
                switch (op) { FUNCTIONS(ORACLE) }
                z.want = single ? mpfr_get_flt(w, rnd) : mpfr_get_d(w, rnd);
                if (fwrite(&z, sizeof z, 1, stdout) != 1)
                    return 1;
            }
        }
    }
    mpfr_clears(x, y, w, (mpfr_ptr)0);
    return fflush(stdout) != 0;
}
#else
#define NAME(fn, ref, args) #fn,
static const char *const names[] = {FUNCTIONS(NAME)};
#define EVAL(fn, ref, args)                                                                        \
    case OP_##fn:                                                                                  \
        got.v = single ? fn##f args : fn args;                                                     \
        break;

int main(int argc, char **argv) {
    if (argc != 2)
        return 2;
    int count = atoi(argv[1]);
    if (count < 1 || count > 1000000)
        return 2;
    const int modes[] = {FE_TONEAREST, FE_DOWNWARD, FE_UPWARD, FE_TOWARDZERO};
    const char *labels[] = {"nearest", "down", "up", "zero"};
    Record z;
    unsigned long long failures = 0;
    for (int id = 0; id < 2 * OPS; id++) {
        int op = id % OPS, single = id >= OPS;
        const char *name = names[op], *suffix = single ? "f" : "";
        int failed = 0;
        for (int n = 0; n < count * 4; n++) {
            if (fread(&z, sizeof z, 1, stdin) != 1 || z.id != id || z.mode != n % 4)
                return 2;
            Value got, want;
            double x = z.a, y = z.b;
            want.v = z.want;
            if (fesetround(modes[z.mode]))
                return 2;
            switch (op) { FUNCTIONS(EVAL) default : return 2; }
            if (want.u == got.u || (isnan(want.v) && isnan(got.v)))
                continue;
            if (++failed <= 4)
                printf("FAIL %s%s %s %a %a want %a got %a\n", name, suffix, labels[z.mode], x, y,
                       want.v, got.v);
        }
        printf("RESULT %s%s %d %d\n", name, suffix, count * 4, failed);
        failures += failed;
    }
    if (fgetc(stdin) != EOF || ferror(stdin))
        return 2;
    printf("comparisons=%llu failures=%llu\n", 8ULL * OPS * count, failures);
    return failures != 0;
}
#endif
