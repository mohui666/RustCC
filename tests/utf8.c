/* Verify every scalar in native executables. Sample the same range in the VM. */
#include <limits.h>
#include <locale.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <uchar.h>
#include <wchar.h>
#include <wctype.h>

int main(int argc, char **argv) {
    unsigned step = argc > 1 ? 1 : 997;
    unsigned count = 0, digest = 2166136261U;
    if (MB_CUR_MAX != 1 || !setlocale(LC_ALL, "C.UTF-8") ||
        MB_CUR_MAX != 4 || MB_LEN_MAX < 4) return 1;

    /* Hexadecimal range endpoints can look like decimal exponents to awk. */
    if (!iswgraph(0xe82) || !iswgraph(0x1e959) || iswgraph(0x1e95a)) return 12;
    for (unsigned c = 0; c < 0x110000; c += step) {
        if (c >= 0xd800 && c <= 0xdfff) continue;
        mbstate_t decode = {}, in16 = {}, out16 = {}, in8 = {}, out8 = {};
        char bytes[4], copy[4];
        char16_t first, last;
        char8_t unit;
        char32_t scalar = ~0u;
        size_t size = c32rtomb(bytes, c, &decode);
        if (size < 1 || size > 4 || !mbsinit(&decode)) return 2;
        for (size_t i = 0; i < size; i++) {
            digest = (digest ^ (unsigned char)bytes[i]) * 16777619U;
            size_t n = mbrtoc32(&scalar, bytes + i, 1, &decode);
            if (i + 1 == size) {
                if (n != (c != 0) || c != scalar || !mbsinit(&decode)) return 3;
            } else if (n != (size_t)-2 || mbsinit(&decode)) return 4;
        }
        if (mbrtoc16(&first, bytes, size, &in16) != (c ? size : 0)) return 5;
        size_t n = c16rtomb(copy, first, &out16);
        if (size == 4) {
            if (n || mbsinit(&in16) || mbsinit(&out16)) return 6;
            if (mbrtoc16(&last, "", 0, &in16) != (size_t)-3 ||
                first != 0xd800 + ((c - 65536) >> 10) ||
                last != 0xdc00 + (c & 1023)) return 7;
            n = c16rtomb(copy, last, &out16);
        }
        if (n != size || memcmp(bytes, copy, size) ||
            !mbsinit(&in16) || !mbsinit(&out16)) return 8;
        for (size_t i = 0; i < size; i++) {
            size_t r = mbrtoc8(&unit, bytes, size, &in8);
            if (r != (i ? (size_t)-3 : (c ? size : 0)) ||
                unit != (unsigned char)bytes[i]) return 9;
            if (c8rtomb(copy, unit, &out8) != (i + 1 == size ? size : 0)) return 10;
        }
        if (memcmp(copy, bytes, size) || !mbsinit(&in8) || !mbsinit(&out8)) return 11;
        count++;
    }
    printf("%u %u\n", count, digest);
    return 0;
}
