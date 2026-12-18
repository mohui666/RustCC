#include <stdio.h>
static unsigned fib(unsigned n) {
    if (n < 2) return n;
    return fib(n - 1) + fib(n - 2);
}
int main(int argc, char **argv) {
    printf("%u\n", fib(29 + argc));
    return 0;
}
